//! Why the settings could not be had: split from [`super`] (its file
//! would pass 500 lines).

use std::io;
use std::path::PathBuf;

use super::problem::Problems;

/// Why the settings could not be had.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SettingsError {
    /// The settings folder could not be made.
    #[error("cannot make the settings folder {}", path.display())]
    Folder {
        /// The folder.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The file could not be read.
    #[error("cannot read config file {}", path.display())]
    Read {
        /// The file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// The first-run file could not be written.
    #[error("cannot write the first-run config file {}", path.display())]
    Write {
        /// The file.
        path: PathBuf,
        /// Why.
        source: io::Error,
    },
    /// No random key could be made.
    #[error("cannot make a random key: {0}")]
    Random(String),
    /// The file is not TOML of the right shape.
    #[error("in config file {}: {message}", path.display())]
    Parse {
        /// The file.
        path: PathBuf,
        /// What the TOML reader said.
        message: String,
    },
    /// The file's own path names another computer or a device (S-2.18):
    /// S-2.18's message.
    #[error("{0}")]
    Refused(String),
    /// The file breaks the checks (S-2.4's message form).
    #[error("in config file {}: {} problem(s): {}", path.display(), problems.len(), problems.joined())]
    Invalid {
        /// The file.
        path: PathBuf,
        /// Every problem found, each where it is (E-1.5).
        problems: Problems,
    },
}
