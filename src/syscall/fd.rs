use crate::{
    mm::{UserBuffer, buffer_from_path},
    task::current_task,
};

pub fn sys_write(fd: usize, ptr: *const u8, len: usize) -> isize {
    let task = current_task().unwrap();
    let (file, token) = {
        let lock = task.inner.borrow();
        let fd = lock.fd_table.get(fd).and_then(|x| x.clone());
        let Some(fd) = fd else {
            return -1;
        };
        (fd, lock.page_table_token)
    };
    if !file.writable() {
        return -1;
    }
    let buffers = buffer_from_path(token, ptr, len);
    let buf = UserBuffer { buf: buffers };
    file.write(buf) as isize
}

pub fn sys_read(fd: usize, buffer: *const u8, len: usize) -> isize {
    let task = current_task().unwrap();
    let (file, token) = {
        let lock = task.inner.borrow();
        let fd = lock.fd_table.get(fd).and_then(|x| x.clone());
        let Some(fd) = fd else {
            return -1;
        };
        (fd, lock.page_table_token)
    };
    if !file.readable() {
        return -1;
    }
    let buffers = buffer_from_path(token, buffer, len);
    let buf = UserBuffer { buf: buffers };
    file.read(buf) as isize
}

pub fn sys_close(fd: usize) -> isize {
    let task = current_task().unwrap();
    task.close_fd(fd)
}
