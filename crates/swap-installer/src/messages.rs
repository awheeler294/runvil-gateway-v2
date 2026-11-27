//! What the installer tells the person, as text (PLAN-SWAP-INSTALLER.md,
//! "Exactly what it does"). 16.31 shows these in Windows message boxes; the
//! command line prints them.

use std::path::{Path, PathBuf};

use crate::find::WORKSHOP;

/// The new Gateway's version, as the installer and the Gateway inside it
/// are built together (16.32).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The new Gateway is in place; `kept_older` names where an older
    /// backup of Workshop's Gateway was kept, when there was one.
    Done {
        /// The older backup's new name.
        kept_older: Option<PathBuf>,
    },
    /// This very build is already in `folder`; nothing was changed.
    AlreadyInPlace {
        /// The Runvil folder.
        folder: PathBuf,
    },
    /// The Gateway inside the file failed its check; nothing was changed.
    Damaged,
    /// No Runvil install was found; nothing was changed.
    NotFound,
    /// Runvil is in a folder only an administrator can change; nothing was
    /// changed.
    NeedsAdmin {
        /// The Runvil folder.
        folder: PathBuf,
    },
    /// The person answered no to `question`; nothing was changed.
    NotConfirmed {
        /// The question answered no.
        question: String,
    },
    /// The folder given (dragged onto the file) is not a Runvil install;
    /// nothing was changed.
    NotRunvilFolder {
        /// The folder given.
        folder: PathBuf,
    },
    /// The Gateway or Workshop still runs from the Runvil folder; nothing
    /// was changed.
    StillRunning,
    /// The Gateway or Workshop file cannot be checked (read-only, say, or
    /// not this account's to change); nothing was changed.
    CannotCheck {
        /// The file.
        file: PathBuf,
        /// Why.
        error: String,
    },
    /// The files in the Runvil folder changed while it waited for an
    /// answer; nothing was changed.
    ChangedMeanwhile {
        /// The Runvil folder.
        folder: PathBuf,
    },
    /// Putting the new Gateway in failed; `detail` says what, and whether
    /// everything was put back.
    Failed {
        /// What happened.
        detail: String,
    },
    /// The test safeguard refused (test builds only); nothing was looked at.
    Refused {
        /// The safeguard's lines.
        reason: String,
    },
}

impl Outcome {
    /// Whether the new Gateway is in place now.
    #[must_use]
    pub fn succeeded(&self) -> bool {
        matches!(self, Self::Done { .. } | Self::AlreadyInPlace { .. })
    }

    /// The text shown to the person.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Done { kept_older } => {
                let done = "Done. Start Workshop as usual; it starts the new Gateway by itself. \
                     To go back, run this file again and choose Switch back.";
                match kept_older {
                    Some(kept) => format!(
                        "{done}\n\nAn older backup of Workshop's Gateway was kept as {}.",
                        kept.display()
                    ),
                    None => done.to_owned(),
                }
            }
            Self::AlreadyInPlace { folder } => format!(
                "This new Runvil Gateway {VERSION} is already in {}. Nothing was changed.",
                folder.display()
            ),
            Self::Damaged => "This file is damaged. Download it again.".to_owned(),
            Self::NotFound => "Runvil was not found on this computer. It is usually in \
                 %LOCALAPPDATA%\\Runvil. If you installed it somewhere else, drag that folder \
                 onto this file."
                .to_owned(),
            Self::NeedsAdmin { folder } => format!(
                "Runvil is installed in {}, which only an administrator can change. This file \
                 cannot put the new Gateway there. Nothing was changed.",
                folder.display()
            ),
            Self::NotConfirmed { question } => format!("{question}\n\nNothing was changed."),
            Self::StillRunning => "The Runvil Gateway is still running. Right-click the Runvil \
                 icon by the clock and choose Quit (and close Workshop), then click Try again."
                .to_owned(),
            Self::NotRunvilFolder { folder } => format!(
                "{} is not a Runvil folder: there is no {WORKSHOP} in it. Drag the folder Runvil \
                 is installed in onto this file. Nothing was changed.",
                folder.display()
            ),
            Self::CannotCheck { file, error } => format!(
                "{} cannot be checked ({error}). It may be read-only, or this account may not be \
                 allowed to change it. Nothing was changed.",
                file.display()
            ),
            Self::ChangedMeanwhile { folder } => format!(
                "The files in {} changed while this was waiting for an answer. Nothing was \
                 changed; run this file again.",
                folder.display()
            ),
            Self::Failed { detail } => format!("The new Gateway could not be put in: {detail}"),
            Self::Refused { reason } => reason.clone(),
        }
    }
}

/// The question asked before anything is changed (step 3).
#[must_use]
pub fn put_in_question(folder: &Path) -> String {
    format!(
        "Put the new Runvil Gateway {VERSION} into {}? Workshop's own Gateway is kept, and you \
         can switch back by running this file again.",
        folder.display()
    )
}

/// The warning when the Gateway in place is already a new one and
/// Workshop's own was not kept (step 5).
#[must_use]
pub fn no_backup_warning(folder: &Path) -> String {
    format!(
        "The Gateway in {} is already a new Gateway, and Workshop's own Gateway was not kept \
         there. Switching back later will need a Runvil reinstall. Go on?",
        folder.display()
    )
}
