use alloc::sync::Arc;

use crate::{BlockDevice, config::BLOCK_SZ};
pub mod manager;

pub struct BlockCache {
    buf: [u8; BLOCK_SZ],
    block_id: usize,
    device: Arc<dyn BlockDevice>,
    modified: bool,
}

impl BlockCache {
    pub fn new(block_id: usize, device: Arc<dyn BlockDevice>) -> Self {
        let mut data = [0; BLOCK_SZ];
        device.read_block(block_id, &mut data);
        Self {
            buf: data,
            block_id: block_id,
            device: device,
            modified: false,
        }
    }
    pub fn sync(&mut self) {
        if !self.modified {
            return;
        }
        self.device.write_block(self.block_id, &self.buf);
        self.modified = false;
    }
    pub fn data(&self) -> &[u8] {
        &self.buf
    }
    pub fn data_mut(&mut self) -> &mut [u8] {
        self.modified = true;
        &mut self.buf
    }
}

impl Drop for BlockCache {
    fn drop(&mut self) {
        self.sync();
    }
}
