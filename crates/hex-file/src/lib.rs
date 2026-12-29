//! What Hex does with the files: reading any part of them, with the changes that are not saved yet,
//! and saving them. Nothing is written until it is asked. No gpui.
//!
//! Every function that reads or writes blocks: call them in the background.

mod buffer;
mod digest;
mod export;
mod sample;
mod save;
mod search;
mod source;

pub use buffer::{Buffer, Snapshot};
pub use digest::{Report, report};
pub use export::{ExportError, export};
pub use sample::{MAP_PARTS, sample};
pub use save::{MAX_BACKUP, SaveError, SavePlan, Saved, backup_path};
pub use search::{CONTEXT_AFTER, CONTEXT_BEFORE, Found, Hit, MAX_HITS, hit, places, search};
pub use source::{FileError, Source};

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

/// How much is read at once by what goes through a whole file.
const CHUNK: usize = 1 << 20;

/// Long work with a file that can be watched and stopped from another thread.
#[derive(Debug, Default)]
pub struct Progress {
    done: AtomicU64,
    stopped: AtomicBool,
}

impl Progress {
    /// The bytes read or written until now.
    pub fn done(&self) -> u64 {
        self.done.load(Ordering::Relaxed)
    }

    pub fn stop(&self) {
        self.stopped.store(true, Ordering::Relaxed);
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::Relaxed)
    }

    fn set(&self, done: u64) {
        self.done.store(done, Ordering::Relaxed);
    }
}

/// Stops the work when it is dropped, with whoever was waiting for it.
#[derive(Debug, Default)]
pub struct Running(pub std::sync::Arc<Progress>);

impl Drop for Running {
    fn drop(&mut self) {
        self.0.stop();
    }
}
