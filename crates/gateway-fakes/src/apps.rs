//! Stand-in folders of other apps, made inside a test's own temporary
//! folder, never the real ones (PLAN-22.md, section 6): for now the
//! Hugging Face hub cache ([`HfCache`]). [`Untouched`] records everything
//! about such a folder, so a test can prove the Gateway left it exactly as
//! it was: every entry's name, kind, size, modified time, a link's target
//! and a file's bytes.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

use crate::{FakeError, sha256_hex};

/// What went wrong with `path`.
fn io(action: &'static str, path: &Path) -> impl FnOnce(std::io::Error) -> FakeError {
    let path = path.to_path_buf();
    move |source| FakeError::Io {
        action,
        path,
        source,
    }
}

/// A stand-in Hugging Face hub cache in Hugging Face's own layout:
/// `models--<org>--<name>/blobs/<sha256>`, `snapshots/<revision>/<path>`
/// (a link to the blob, or a copy where links cannot be made, as Hugging
/// Face's client does on Windows) and `refs/main`.
#[derive(Debug, Clone)]
pub struct HfCache {
    root: PathBuf,
}

impl HfCache {
    /// A cache at `root`, made empty when missing.
    ///
    /// # Errors
    ///
    /// When the folder cannot be made.
    pub fn new(root: &Path) -> Result<Self, FakeError> {
        fs::create_dir_all(root).map_err(io("make", root))?;
        Ok(Self {
            root: root.to_path_buf(),
        })
    }

    /// The cache folder.
    #[must_use]
    pub fn root(&self) -> &Path {
        &self.root
    }

    /// Adds `files` (path in the repo, bytes) to the snapshot `revision` of
    /// `repo` (`org/name`, spelled as the folder will be), and points
    /// `refs/main` at it; the snapshot's folder.
    ///
    /// # Errors
    ///
    /// When a folder or file cannot be made, or `repo` is not `org/name`.
    pub fn add(
        &self,
        repo: &str,
        revision: &str,
        files: &[(&str, &[u8])],
    ) -> Result<PathBuf, FakeError> {
        let Some((org, name)) = repo.split_once('/') else {
            return Err(FakeError::Process(format!("{repo} is not org/name")));
        };
        let repo_dir = self.root.join(format!("models--{org}--{name}"));
        let blobs = repo_dir.join("blobs");
        let snapshot = repo_dir.join("snapshots").join(revision);
        let refs = repo_dir.join("refs");
        for folder in [&blobs, &snapshot, &refs] {
            fs::create_dir_all(folder).map_err(io("make", folder))?;
        }
        for (path, bytes) in files {
            let blob = blobs.join(sha256_hex(bytes));
            fs::write(&blob, bytes).map_err(io("write", &blob))?;
            let file = path
                .split('/')
                .fold(snapshot.clone(), |place, part| place.join(part));
            if let Some(folder) = file.parent() {
                fs::create_dir_all(folder).map_err(io("make", folder))?;
            }
            if !link(&blob, &file) {
                fs::copy(&blob, &file).map_err(io("copy into", &file))?;
            }
        }
        let main = refs.join("main");
        fs::write(&main, revision).map_err(io("write", &main))?;
        Ok(snapshot)
    }
}

/// Makes `file` a link to `blob`; whether it could.
fn link(blob: &Path, file: &Path) -> bool {
    #[cfg(windows)]
    let made = std::os::windows::fs::symlink_file(blob, file);
    #[cfg(not(windows))]
    let made = std::os::unix::fs::symlink(blob, file);
    made.is_ok()
}

/// One entry under a folder, as [`Untouched`] records it.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Entry {
    path: PathBuf,
    kind: &'static str,
    size: u64,
    modified: Option<SystemTime>,
    link: Option<PathBuf>,
    bytes: Option<Vec<u8>>,
}

/// Everything about a folder and what is under it, links not followed.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Untouched(Vec<Entry>);

impl Untouched {
    /// Records `root` and everything under it.
    ///
    /// # Errors
    ///
    /// When an entry cannot be read.
    pub fn record(root: &Path) -> Result<Self, FakeError> {
        let mut entries = vec![entry(root)?];
        walk(root, &mut entries)?;
        Ok(Self(entries))
    }

    /// Checks that `root` is still exactly as recorded.
    ///
    /// # Errors
    ///
    /// When it cannot be read, or the first difference found, in words.
    pub fn check(&self, root: &Path) -> Result<(), FakeError> {
        let now = Self::record(root)?;
        for (before, after) in self.0.iter().zip(&now.0) {
            if before != after {
                return Err(FakeError::Process(format!(
                    "changed: {} (was {:?}, size {}, modified {:?}; now {:?}, size {}, modified {:?})",
                    after.path.display(),
                    before.kind,
                    before.size,
                    before.modified,
                    after.kind,
                    after.size,
                    after.modified
                )));
            }
        }
        if self.0.len() == now.0.len() {
            Ok(())
        } else {
            Err(FakeError::Process(format!(
                "{} entries before, {} now",
                self.0.len(),
                now.0.len()
            )))
        }
    }
}

/// `path` as recorded.
fn entry(path: &Path) -> Result<Entry, FakeError> {
    let meta = fs::symlink_metadata(path).map_err(io("look at", path))?;
    let kind = if meta.file_type().is_symlink() {
        "link"
    } else if meta.is_dir() {
        "folder"
    } else {
        "file"
    };
    let link = match kind {
        "link" => Some(fs::read_link(path).map_err(io("read the link", path))?),
        _ => None,
    };
    let bytes = match kind {
        "file" => Some(fs::read(path).map_err(io("read", path))?),
        _ => None,
    };
    Ok(Entry {
        path: path.to_path_buf(),
        kind,
        size: meta.len(),
        modified: meta.modified().ok(),
        link,
        bytes,
    })
}

/// Records everything under `folder`, in name order, into `entries`.
fn walk(folder: &Path, entries: &mut Vec<Entry>) -> Result<(), FakeError> {
    let mut paths: Vec<PathBuf> = fs::read_dir(folder)
        .map_err(io("list", folder))?
        .map(|item| item.map(|item| item.path()).map_err(io("list", folder)))
        .collect::<Result<_, _>>()?;
    paths.sort();
    for path in paths {
        let found = entry(&path)?;
        let is_folder = found.kind == "folder";
        entries.push(found);
        if is_folder {
            walk(&path, entries)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::{HfCache, Untouched};
    use crate::TestDir;

    #[test]
    fn a_cache_in_hugging_face_s_layout_and_the_untouched_check() {
        let dir = TestDir::new("apps-hf-cache").unwrap();
        let cache = HfCache::new(&dir.path().join("hub")).unwrap();
        let snapshot = cache
            .add(
                "acme/Tiny-GGUF",
                "abc",
                &[("sub/Tiny-Q4_K_M.gguf", b"tiny")],
            )
            .unwrap();
        let file = snapshot.join("sub").join("Tiny-Q4_K_M.gguf");
        assert_eq!(std::fs::read(&file).unwrap(), b"tiny");
        let repo = cache.root().join("models--acme--Tiny-GGUF");
        assert_eq!(
            std::fs::read_to_string(repo.join("refs").join("main")).unwrap(),
            "abc"
        );
        let before = Untouched::record(cache.root()).unwrap();
        before.check(cache.root()).unwrap();
        std::fs::write(cache.root().join("new.txt"), b"x").unwrap();
        assert!(before.check(cache.root()).is_err());
        dir.remove().unwrap();
    }
}
