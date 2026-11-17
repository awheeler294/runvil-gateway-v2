//! A temporary folder per test (R-40).

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use crate::HarnessError;

/// How long removing a test folder keeps retrying: on Windows a process that
/// has just exited, or a virus scanner, can hold its files for a moment.
const REMOVE_DEADLINE: Duration = Duration::from_secs(10);

/// A test's own folder inside the computer's temporary folder, named from the
/// test, the process id and a counter. It holds the Gateway's home folder
/// (`home`) and serves as its temporary folder. Call [`TestHome::remove`] at
/// the end of the test; dropping it without that removes it too, but cannot
/// fail the test.
#[derive(Debug)]
pub struct TestHome {
    root: PathBuf,
    removed: bool,
}

impl TestHome {
    /// Makes a fresh folder for the test `test_name`.
    ///
    /// # Errors
    ///
    /// When the folder or its `home` folder cannot be made (a folder of the
    /// same name already exists, for one).
    pub fn new(test_name: &str) -> Result<Self, HarnessError> {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let name: String = test_name
            .chars()
            .map(|c| {
                if c.is_ascii_alphanumeric() || c == '_' {
                    c
                } else {
                    '-'
                }
            })
            .collect();
        let root = std::env::temp_dir().join(format!("rgw-{name}-{}-{count}", std::process::id()));
        fs::create_dir(&root).map_err(|source| HarnessError::Io {
            action: "make the test folder",
            path: root.clone(),
            source,
        })?;
        let home = Self {
            root,
            removed: false,
        };
        fs::create_dir(home.home()).map_err(|source| HarnessError::Io {
            action: "make the home folder",
            path: home.home(),
            source,
        })?;
        Ok(home)
    }

    /// The test folder; the Gateway's temporary folder.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// The Gateway's home folder, `<root>/home`.
    #[must_use]
    pub fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// Removes the folder and checks it is gone.
    ///
    /// # Errors
    ///
    /// When it cannot be removed, or is still there afterwards.
    pub fn remove(mut self) -> Result<(), HarnessError> {
        self.removed = true;
        remove_tree(&self.root)
    }
}

impl Drop for TestHome {
    fn drop(&mut self) {
        if !self.removed
            && let Err(error) = remove_tree(&self.root)
        {
            eprintln!("{error}");
        }
    }
}

/// Removes `path`, retrying until [`REMOVE_DEADLINE`], and checks it is gone.
fn remove_tree(path: &Path) -> Result<(), HarnessError> {
    let deadline = Instant::now() + REMOVE_DEADLINE;
    loop {
        match fs::remove_dir_all(path) {
            Ok(()) => break,
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => break,
            Err(source) if Instant::now() >= deadline => {
                return Err(HarnessError::Io {
                    action: "remove the test folder",
                    path: path.to_path_buf(),
                    source,
                });
            }
            Err(_) => std::thread::sleep(Duration::from_millis(50)),
        }
    }
    if path.exists() {
        return Err(HarnessError::NotRemoved(path.to_path_buf()));
    }
    Ok(())
}
