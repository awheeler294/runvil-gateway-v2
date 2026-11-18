//! A folder per unit test inside the temporary folder, removed at the end
//! and checked to be gone (R-40).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// One test's folder.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    /// A fresh folder for the test `test`.
    pub(crate) fn new(test: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "rgw-unit-llama-{test}-{}-{count}",
            std::process::id()
        ));
        fs::create_dir(&root).unwrap();
        Self(root)
    }

    /// The folder.
    pub(crate) fn path(&self) -> &Path {
        &self.0
    }

    /// `relative` inside the folder.
    pub(crate) fn join(&self, relative: impl AsRef<Path>) -> PathBuf {
        self.0.join(relative)
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let removed = fs::remove_dir_all(&self.0);
        if !std::thread::panicking() {
            removed.unwrap();
            assert!(!self.0.exists());
        }
    }
}
