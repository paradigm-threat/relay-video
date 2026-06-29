use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

/// Coalesces render jobs; bump generation to cancel in-flight work.
#[derive(Debug, Clone)]
pub struct RenderQueue {
    generation: Arc<AtomicU64>,
    cancelled: Arc<AtomicBool>,
}

impl Default for RenderQueue {
    fn default() -> Self {
        Self::new()
    }
}

impl RenderQueue {
    pub fn new() -> Self {
        Self {
            generation: Arc::new(AtomicU64::new(0)),
            cancelled: Arc::new(AtomicBool::new(false)),
        }
    }

    pub fn generation(&self) -> u64 {
        self.generation.load(Ordering::SeqCst)
    }

    /// Call on every structural or transition edit.
    pub fn bump_edit(&self) -> u64 {
        self.cancelled.store(true, Ordering::SeqCst);
        let g = self.generation.fetch_add(1, Ordering::SeqCst) + 1;
        self.cancelled.store(false, Ordering::SeqCst);
        g
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancelled.load(Ordering::SeqCst)
    }

    pub fn should_abort(&self, job_generation: u64) -> bool {
        self.is_cancelled() || job_generation != self.generation()
    }
}
