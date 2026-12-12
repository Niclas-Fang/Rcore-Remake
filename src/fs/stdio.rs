use crate::{
    fs::File,
    sbi::{getchar, putchar},
    task::suspend_current_and_run_next,
};

pub struct Stdin;
pub struct Stdout;

impl File for Stdin {
    fn readable(&self) -> bool {
        true
    }
    fn writable(&self) -> bool {
        false
    }
    fn read(&self, mut buf: crate::mm::UserBuffer) -> usize {
        assert_eq!(buf.len(), 1);
        let c = loop {
            let value = getchar() as i8;
            if value == -1 {
                suspend_current_and_run_next();
            } else {
                break value;
            }
        };
        buf.buf[0][0] = c as u8;
        1
    }
    fn write(&self, _buf: crate::mm::UserBuffer) -> usize {
        unimplemented!();
    }
}

impl File for Stdout {
    fn readable(&self) -> bool {
        false
    }
    fn writable(&self) -> bool {
        true
    }
    fn read(&self, _buf: crate::mm::UserBuffer) -> usize {
        unimplemented!()
    }
    fn write(&self, buf: crate::mm::UserBuffer) -> usize {
        let len = buf.len();
        for i in buf.buf {
            for c in i {
                putchar(*c);
            }
        }
        len
    }
}
