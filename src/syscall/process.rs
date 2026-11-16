use alloc::sync::Arc;
use log::trace;
use riscv::register::time;

use crate::{
    loader::get_app_data_by_name,
    mm::{refmut_from_path, str_from_path},
    task::{
        add_task, current_task, current_user_token, exit_current_and_run_next,
        suspend_current_and_run_next,
    },
};
pub fn sys_exit(exit_code: i32) -> ! {
    trace!("[kernel] sys_exit with code {exit_code}");
    exit_current_and_run_next(exit_code)
}

pub fn sys_yield() -> usize {
    suspend_current_and_run_next();
    0
}

pub fn sys_get_time() -> usize {
    trace!("[kernel] sys_get_time");
    time::read()
}

pub fn sys_fork() -> usize {
    let parent = current_task().expect("There is no task task running!");
    let child = parent.fork();
    let pid = child.pid.0;
    add_task(child);
    pid
}

pub fn sys_exec(path: usize) -> isize {
    let token = current_user_token();
    let name = str_from_path(token, path);
    let Some(bin) = get_app_data_by_name(&name) else {
        return -1;
    };
    let task = current_task().expect("There is no task task running!");
    task.exec(bin);
    0
}

pub fn sys_waitpid(pid: isize, exit_code: *mut i32) -> isize {
    let parent = current_task().expect("No task running!");
    let mut lock = parent.inner.borrow_mut();
    if !lock
        .children
        .iter()
        .any(|p| pid == -1 || pid as usize == p.pid.0)
    {
        return -1;
    }
    let pair = lock
        .children
        .iter()
        .enumerate()
        .find(|(_, p)| p.is_zombie() && (pid == -1 || p.pid.0 == pid as usize));
    let Some((idx, _)) = pair else {
        return -2;
    };
    let child = lock.children.remove(idx);
    assert_eq!(Arc::strong_count(&child), 1);
    let token = lock.page_table_token;
    let bufs = refmut_from_path(token, exit_code as *const i32);
    *bufs = child.inner.borrow().exit_code;
    child.pid.0 as isize
}

pub fn sys_getpid() -> isize {
    current_task().map(|x| x.pid.0 as isize).unwrap_or(-1)
}
