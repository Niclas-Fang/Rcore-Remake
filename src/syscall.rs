mod fd;
mod process;

use crate::config::{
    SYS_CLOSE, SYS_EXEC, SYS_EXIT, SYS_FORK, SYS_GET_TIME, SYS_GETPID, SYS_READ, SYS_WAITPID,
    SYS_WRITE, SYS_YIELD,
};

pub fn sys_call(which: usize, args: [usize; 3]) -> usize {
    match which {
        SYS_WRITE => fd::sys_write(args[0], args[1] as *const u8, args[2]) as usize,
        SYS_EXIT => process::sys_exit(args[0] as i32),
        SYS_YIELD => process::sys_yield(),
        SYS_GET_TIME => process::sys_get_time(),
        SYS_FORK => process::sys_fork(),
        SYS_EXEC => process::sys_exec(args[0]) as usize,
        SYS_READ => fd::sys_read(args[0], args[1] as *const u8, args[2]) as usize,
        SYS_WAITPID => process::sys_waitpid(args[0] as isize, args[1] as *mut i32) as usize,
        SYS_GETPID => process::sys_getpid() as usize,
        SYS_CLOSE => fd::sys_close(args[0]) as usize,
        _ => {
            panic!("Unsupported sys_call");
        }
    }
}
