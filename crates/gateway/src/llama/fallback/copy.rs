//! The processor-only copy a replay runs from (S-13.38):
//! `<home>/.runvil/runtime/llama-cpu-<16 hex digits>`, holding the owner
//! file `runvil-gateway-owner.pid` with the Gateway's process id, and hard
//! links (copies where linking fails) of the model server program and every
//! shared library beside it except the graphics ones. The owner file is
//! written first, so a copy left part way still has its owner and a later
//! start removes it (S-1.16); when removed, it goes last.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// The owner file's name.
pub(crate) const OWNER_FILE: &str = "runvil-gateway-owner.pid";

/// The start of a copy's folder name.
pub(crate) const PREFIX: &str = "llama-cpu-";

/// How long a removal is retried while Windows still holds the files of a
/// model server that has just exited (S-13.38, S-1.16).
pub(crate) const REMOVE_RETRY: Duration = Duration::from_secs(3);

/// llama.cpp's graphics libraries: `ggml-` (or `libggml-`) and one of
/// these (S-13.38).
const GRAPHICS: [&str; 9] = [
    "cann", "cuda", "hip", "metal", "musa", "opencl", "sycl", "virtgpu", "vulkan",
];

/// A processor-only copy, removed (once) when dropped or asked.
#[derive(Debug)]
pub(crate) struct Copy {
    folder: PathBuf,
    program: PathBuf,
    removed: AtomicBool,
}

impl Copy {
    /// The copy's program.
    pub(crate) fn program(&self) -> &Path {
        &self.program
    }

    /// Removes the folder, retried for 3 seconds, the owner file last; a
    /// second call does nothing. A folder that cannot be removed is left
    /// for the next start (S-1.16).
    pub(crate) fn remove(&self) {
        if self.removed.swap(true, Ordering::Relaxed) {
            return;
        }
        if let Err(error) = remove_folder(&self.folder, REMOVE_RETRY) {
            tracing::warn!(
                "cannot remove the processor-only copy {} ({error}); the next start removes it",
                self.folder.display()
            );
        }
    }
}

impl Drop for Copy {
    fn drop(&mut self) {
        self.remove();
    }
}

/// Removes `copy`, if there is one.
pub(crate) fn remove_if(copy: Option<&Copy>) {
    if let Some(copy) = copy {
        copy.remove();
    }
}

/// Whether the lower-case file `name` is a shared library (S-13.38).
fn is_library(name: &str) -> bool {
    Path::new(name)
        .extension()
        .is_some_and(|extension| extension == "dll" || extension == "dylib")
        || name.contains(".so")
}

/// The lower-case `name` without a leading `lib` before `ggml-`.
fn ggml_name(name: &str) -> &str {
    name.strip_prefix("lib")
        .filter(|rest| rest.starts_with("ggml-"))
        .unwrap_or(name)
}

/// Whether the lower-case library `name` is a graphics one.
fn is_graphics(name: &str) -> bool {
    ggml_name(name)
        .strip_prefix("ggml-")
        .is_some_and(|rest| GRAPHICS.iter().any(|library| rest.starts_with(library)))
}

/// Whether the lower-case library `name` is the processor one.
fn is_processor(name: &str) -> bool {
    ggml_name(name).starts_with("ggml-cpu")
}

/// A hard link of `from` at `to`, else a copy.
fn link(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to).or_else(|_| fs::copy(from, to).map(|_| ()))
}

/// `context` and `error` as one reason.
fn reason(context: &str, path: &Path, error: &io::Error) -> String {
    format!("{context} {}: {error}", path.display())
}

/// A new, empty copy folder in `runtime_dir`, never one that exists.
fn new_folder(runtime_dir: &Path) -> Result<PathBuf, String> {
    fs::create_dir_all(runtime_dir).map_err(|error| reason("cannot make", runtime_dir, &error))?;
    let mut last = String::new();
    for _ in 0..5 {
        let key = crate::settings::new_key().map_err(|error| error.to_string())?;
        let folder = runtime_dir.join(format!("{PREFIX}{}", key.get(..16).unwrap_or(&key)));
        match fs::create_dir(&folder) {
            Ok(()) => return Ok(folder),
            Err(error) => last = reason("cannot make", &folder, &error),
        }
    }
    Err(last)
}

/// Makes a processor-only copy of the install of `program` in
/// `runtime_dir` (S-13.38). Without a processor library the folder is
/// removed and the reason given.
pub(crate) fn make(runtime_dir: &Path, program: &Path) -> Result<Copy, String> {
    let (Some(source), Some(program_name)) = (program.parent(), program.file_name()) else {
        return Err(format!(
            "{} names no program in a folder",
            program.display()
        ));
    };
    let folder = new_folder(runtime_dir)?;
    let copy = Copy {
        program: folder.join(program_name),
        folder,
        removed: AtomicBool::new(false),
    };
    let owner = copy.folder.join(OWNER_FILE);
    fs::write(&owner, std::process::id().to_string())
        .map_err(|error| reason("cannot write", &owner, &error))?;
    link(program, &copy.program).map_err(|error| reason("cannot link", program, &error))?;
    let entries = fs::read_dir(source).map_err(|error| reason("cannot read", source, &error))?;
    let mut processor = false;
    for entry in entries {
        let entry = entry.map_err(|error| reason("cannot read", source, &error))?;
        let name = entry.file_name();
        let lower = name.to_string_lossy().to_lowercase();
        let is_file = entry.file_type().is_ok_and(|kind| kind.is_file());
        if !is_file || name == program_name || !is_library(&lower) || is_graphics(&lower) {
            continue;
        }
        processor |= is_processor(&lower);
        let from = entry.path();
        link(&from, &copy.folder.join(&name))
            .map_err(|error| reason("cannot link", &from, &error))?;
    }
    if !processor {
        return Err(format!(
            "{} holds no processor library (ggml-cpu)",
            source.display()
        ));
    }
    Ok(copy)
}

/// Removes `folder` (a copy), the owner file last, retrying for `retry`
/// while a file is still held. A folder already gone counts as removed.
pub(crate) fn remove_folder(folder: &Path, retry: Duration) -> io::Result<()> {
    let deadline = Instant::now() + retry;
    loop {
        match remove_once(folder) {
            Ok(()) => return Ok(()),
            Err(error) if Instant::now() >= deadline => return Err(error),
            Err(_) => thread::sleep(Duration::from_millis(50)),
        }
    }
}

/// Whether `meta` (read without following links) is a link: a symbolic
/// link, a junction or any other reparse point.
fn is_link(meta: &fs::Metadata) -> bool {
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt as _;
        /// `FILE_ATTRIBUTE_REPARSE_POINT`.
        const REPARSE_POINT: u32 = 0x400;
        if meta.file_attributes() & REPARSE_POINT != 0 {
            return true;
        }
    }
    meta.file_type().is_symlink()
}

/// Removes the link at `path` itself, never what it points to (a link to
/// a folder is removed as a folder on Windows).
fn remove_link(path: &Path) -> io::Result<()> {
    fs::remove_dir(path).or_else(|_| fs::remove_file(path))
}

/// One try of [`remove_folder`]. A `folder` that is itself a link loses
/// only the link, checked before each try.
fn remove_once(folder: &Path) -> io::Result<()> {
    match fs::symlink_metadata(folder) {
        Ok(meta) if is_link(&meta) => return remove_link(folder),
        Ok(_) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(()),
        Err(error) => return Err(error),
    }
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        if entry.file_name() == OWNER_FILE {
            continue;
        }
        let path = entry.path();
        let meta = fs::symlink_metadata(&path)?;
        if is_link(&meta) {
            remove_link(&path)?;
        } else if meta.is_dir() {
            fs::remove_dir_all(&path)?;
        } else {
            fs::remove_file(&path)?;
        }
    }
    match fs::remove_file(folder.join(OWNER_FILE)) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => return Err(error),
    }
    fs::remove_dir(folder)
}

#[cfg(test)]
#[path = "copy-tests.rs"]
mod tests;
