use alloc::vec::Vec;

pub struct UserBuffer<'a> {
    pub buf: Vec<&'a mut [u8]>,
}

impl UserBuffer<'_> {
    pub fn len(&self) -> usize {
        self.buf.iter().map(|x| x.len()).sum()
    }
}
