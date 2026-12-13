use alloc::{collections::VecDeque, sync::Arc};
use spin::Mutex;

use crate::{BlockDevice, block_cache::BlockCache};

pub struct BlockCacheManager {
    caches: VecDeque<(usize, Arc<Mutex<BlockCache>>)>,
}

impl BlockCacheManager {
    pub fn new() -> Self {
        Self {
            caches: VecDeque::new(),
        }
    }

    pub fn get_block_cache(
        &mut self,
        block_id: usize,
        device: Arc<dyn BlockDevice>,
    ) -> Arc<Mutex<BlockCache>> {
        if let Some((_, cache)) = self.caches.iter().find(|(x, _)| *x == block_id) {
            return Arc::clone(cache);
        }
        if self.caches.len() >= 16 {
            let idx = self
                .caches
                .iter()
                .position(|(_, x)| Arc::strong_count(x) == 1)
                .expect("Out of Cache!");
            drop(self.caches.remove(idx));
        }
        let cache = Arc::new(Mutex::new(BlockCache::new(block_id, device)));
        self.caches.push_back((block_id, Arc::clone(&cache)));
        cache
    }
    pub fn sync_all(&self) {
        for (_, i) in self.caches.iter() {
            i.lock().sync();
        }
    }
}
