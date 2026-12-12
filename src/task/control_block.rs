use super::{
    TaskContext,
    pid::{self, KernelStack, PidHandle},
};
use crate::{
    config::{TRAP_CONTEXT, USER_BASE_VA},
    fs::{File, Stdin, Stdout},
    mm::{MemorySet, PhyPageNum, VirtAddr, kernel_satp, remap_trap_context},
    sync_refcell::SyncRefCell,
    task::{control_block::Status::Zombie, pid::pid_alloc},
    trap::{TrapContext, trap_handler},
};
use alloc::vec;
use alloc::{
    sync::{Arc, Weak},
    vec::Vec,
};

pub struct TaskControlBlockInner {
    pub status: Status,
    pub context: TaskContext,
    pub memory_set: MemorySet,
    pub page_table_token: usize,
    pub trap_cx_ppn: PhyPageNum,
    pub parent: Option<Weak<TaskControlBlock>>,
    pub children: Vec<Arc<TaskControlBlock>>,
    pub exit_code: i32,
    pub fd_table: Vec<Option<Arc<dyn File>>>,
    base_size: usize,
}
pub struct TaskControlBlock {
    pub pid: PidHandle,
    pub kernel_stack: KernelStack,
    pub inner: SyncRefCell<TaskControlBlockInner>,
}
#[derive(Clone, Copy, PartialEq)]
pub enum Status {
    Ready,
    Running,
    Zombie,
}

impl TaskControlBlock {
    pub fn new(bin: &[u8]) -> Self {
        let pid = pid::pid_alloc();
        let kernel_stack = KernelStack::new(pid.0);

        let memory_set = MemorySet::from_bin(bin);
        let task_inner = TaskControlBlockInner {
            context: TaskContext::goto_restore(TRAP_CONTEXT),
            status: Status::Ready,
            page_table_token: memory_set.token(),
            trap_cx_ppn: memory_set
                .translate(VirtAddr(TRAP_CONTEXT).floor())
                .unwrap(),
            memory_set,
            parent: None,
            children: vec![],
            base_size: USER_BASE_VA,
            fd_table: vec![
                Some(Arc::new(Stdin)),
                Some(Arc::new(Stdout)),
                Some(Arc::new(Stdout)),
            ],
            exit_code: 0,
        };
        let cx_ptr = task_inner.trap_cx_ppn.get_bytes_array().as_mut_ptr() as *mut TrapContext;
        unsafe {
            cx_ptr.write(TrapContext::init(
                USER_BASE_VA,
                TRAP_CONTEXT,
                kernel_satp(),
                task_inner.page_table_token,
                kernel_stack.sp(),
                trap_handler as *const () as usize,
            ));
        };
        TaskControlBlock {
            pid,
            kernel_stack,
            inner: unsafe { SyncRefCell::new(task_inner) },
        }
    }
    pub fn fork(self: &Arc<Self>) -> Arc<Self> {
        let memory_set = MemorySet::from_parent(&self.inner.borrow_mut().memory_set);
        let trap_cx_ppn = memory_set
            .translate(VirtAddr(TRAP_CONTEXT).floor())
            .unwrap();
        let pid = pid_alloc();
        let kernel_stack = KernelStack::new(pid.0);
        let page_table_token = memory_set.token();
        let trap_cx = unsafe { ((trap_cx_ppn.0 << 12) as *mut TrapContext).as_mut_unchecked() };
        trap_cx.kernel_sp = kernel_stack.sp();
        trap_cx.x[10] = 0;
        trap_cx.user_satp = page_table_token;

        let inner = TaskControlBlockInner {
            context: TaskContext::goto_restore(TRAP_CONTEXT),
            status: Status::Ready,
            parent: Some(Arc::downgrade(self)),
            memory_set,
            page_table_token,
            trap_cx_ppn,
            children: vec![],
            exit_code: 0,
            fd_table: self.inner.borrow().fd_table.clone(),
            base_size: USER_BASE_VA,
        };
        let child = unsafe {
            Arc::new(TaskControlBlock {
                pid,
                kernel_stack,
                inner: SyncRefCell::new(inner),
            })
        };
        self.inner.borrow_mut().children.push(child.clone());
        child
    }
    pub fn exec(&self, bin: &[u8]) {
        let memory_set = MemorySet::from_bin(bin);
        let trap_cx_ppn = memory_set
            .translate(VirtAddr(TRAP_CONTEXT).floor())
            .unwrap();
        let page_table_token = memory_set.token();

        let cx_ptr = trap_cx_ppn.get_bytes_array().as_mut_ptr() as *mut TrapContext;
        unsafe {
            cx_ptr.write(TrapContext::init(
                USER_BASE_VA,
                TRAP_CONTEXT,
                kernel_satp(),
                page_table_token,
                self.kernel_stack.sp(),
                trap_handler as *const () as usize,
            ));
        }
        remap_trap_context(trap_cx_ppn);

        let mut inner = self.inner.borrow_mut();
        inner.trap_cx_ppn = trap_cx_ppn;
        inner.page_table_token = page_table_token;
        inner.memory_set = memory_set;
    }
    pub fn is_zombie(&self) -> bool {
        self.inner.borrow().status == Zombie
    }
    pub fn close_fd(&self, fd: usize) -> isize {
        let mut lock = self.inner.borrow_mut();
        let Some(fd) = lock.fd_table.get_mut(fd) else {
            return -1;
        };
        let Some(_) = fd.take() else {
            return -1;
        };
        0
    }
    pub fn alloc_fd(&self) -> usize {
        let mut lock = self.inner.borrow_mut();
        let fd_table = &mut lock.fd_table;
        let Some(idx) = fd_table.iter().position(|x| x.is_none()) else {
            fd_table.push(None);
            return fd_table.len() - 1;
        };
        idx
    }
}
