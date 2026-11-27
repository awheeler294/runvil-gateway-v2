//! Renames that never replace a file, and undoing them.

use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// One rename.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Move {
    /// The file renamed.
    pub from: PathBuf,
    /// Its new name, which must be free.
    pub to: PathBuf,
}

impl Move {
    /// Renaming `from` to `to`.
    #[must_use]
    pub fn new(from: &Path, to: &Path) -> Self {
        Self {
            from: from.to_path_buf(),
            to: to.to_path_buf(),
        }
    }
}

/// A failed [`apply`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Failure {
    /// What failed.
    pub step: String,
    /// Renames that could not be undone.
    pub not_put_back: Vec<String>,
}

impl Failure {
    /// What happened, and whether everything was put back, as a sentence.
    #[must_use]
    pub fn sentence(&self) -> String {
        if self.not_put_back.is_empty() {
            format!("{}. Everything was put back as it was.", self.step)
        } else {
            format!(
                "{}. These could not be put back: {}. Run this file again (it finishes a \
                 half-done change), or reinstall Runvil if Workshop cannot start its Gateway.",
                self.step,
                self.not_put_back.join("; ")
            )
        }
    }
}

/// What a failed move's `error` means, in plain words: a drive that cannot
/// make file links (FAT32, exFAT, some network drives: Windows says
/// `ERROR_INVALID_FUNCTION` or `ERROR_NOT_SUPPORTED`) is said so, any other
/// error as Windows words it.
#[must_use]
pub fn in_plain_words(error: &io::Error) -> String {
    /// `ERROR_INVALID_FUNCTION` and `ERROR_NOT_SUPPORTED`.
    const NO_LINKS: [i32; 2] = [1, 50];
    if cfg!(windows)
        && error
            .raw_os_error()
            .is_some_and(|code| NO_LINKS.contains(&code))
    {
        "the drive it is on cannot make file links, which this file needs to rename files \
         safely (NTFS drives, where Windows keeps %LOCALAPPDATA%, can)"
            .to_owned()
    } else {
        error.to_string()
    }
}

/// Moves `from` to `to` on the same drive, never replacing a file at `to`:
/// the new name is made as a second link to the file, which Windows refuses
/// at once when the name is taken, then the old name is removed. Stopped
/// between the two, both names hold the same file, so nothing is lost.
///
/// # Errors
///
/// `AlreadyExists` when `to` is taken; any other error from making or
/// removing a name (the new name is then taken back).
pub fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    fs::hard_link(from, to)?;
    if let Err(error) = fs::remove_file(from) {
        // The new name is the same file as the old one: nothing is lost.
        let _ = fs::remove_file(to);
        return Err(error);
    }
    Ok(())
}

/// Makes each move in order; on a failure undoes the ones made, newest
/// first, with moves that never replace a file either.
///
/// # Errors
///
/// The failed step, and any move that could not be undone.
pub fn apply(moves: &[Move]) -> Result<(), Failure> {
    for (made, step) in moves.iter().enumerate() {
        if let Err(error) = move_file(&step.from, &step.to) {
            let not_put_back = moves[..made]
                .iter()
                .rev()
                .filter_map(|done| {
                    move_file(&done.to, &done.from).err().map(|error| {
                        format!(
                            "{} (still named {}: {})",
                            done.from.display(),
                            done.to.display(),
                            in_plain_words(&error)
                        )
                    })
                })
                .collect();
            return Err(Failure {
                step: format!(
                    "{} could not be renamed to {} ({})",
                    step.from.display(),
                    step.to.display(),
                    in_plain_words(&error)
                ),
                not_put_back,
            });
        }
    }
    Ok(())
}
