//! Small file trees in temporary folders, for the checks' own tests.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};

/// A folder for one test, inside the computer's temporary folder, named from
/// the test, the process id and a counter (R-40); removed, and checked to be
/// gone, when dropped.
pub(crate) struct Fixture {
    root: PathBuf,
}

impl Fixture {
    /// Makes an empty folder for the test `test`.
    pub(crate) fn new(test: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("rgw-xtask-{test}-{}-{count}", std::process::id()));
        fs::create_dir(&root).unwrap();
        Self { root }
    }

    /// The fixture's root folder.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Writes `text` to `relative` (with `/` separators), making folders.
    pub(crate) fn write(&self, relative: &str, text: &str) -> &Self {
        let path = self.root.join(relative);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, text).unwrap();
        self
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        let removed = fs::remove_dir_all(&self.root);
        // While a test is already failing, a second panic would abort and
        // hide the real failure: then the removal is only best effort.
        if std::thread::panicking() {
            return;
        }
        removed.unwrap();
        assert!(
            !self.root.exists(),
            "{} was not removed",
            self.root.display()
        );
    }
}

#[cfg(test)]
mod tests {
    use super::Fixture;

    #[test]
    fn a_failing_test_keeps_its_own_panic_message() {
        let result = std::panic::catch_unwind(|| {
            let fixture = Fixture::new("panicking");
            std::fs::remove_dir_all(fixture.root()).unwrap();
            panic!("the real failure");
        });
        let payload = result.unwrap_err();
        assert_eq!(payload.downcast_ref::<&str>(), Some(&"the real failure"));
    }
}
