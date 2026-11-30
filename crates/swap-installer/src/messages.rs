//! What the installer tells the person, as text (PLAN-SWAP-INSTALLER.md,
//! "Exactly what it does" and "Switch back"). Release builds show it in
//! Windows message boxes; `--yes` and the test builds print it.

use std::path::{Path, PathBuf};

use time::OffsetDateTime;

use crate::find::{BACKUP, SWITCHER, WORKSHOP};

/// The new Gateway's version, as the installer and the Gateway inside it
/// are built together (16.32).
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// How a run ended.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Outcome {
    /// The new Gateway is in place; `kept_older` names where an older
    /// backup of Workshop's Gateway was kept, `runvil_copy` where the
    /// `.runvil` folder was copied, when they were.
    Done {
        /// The older backup's new name.
        kept_older: Option<PathBuf>,
        /// The copy of the `.runvil` folder.
        runvil_copy: Option<PathBuf>,
    },
    /// This very build is already in `folder`; nothing was changed.
    AlreadyInPlace {
        /// The Runvil folder.
        folder: PathBuf,
        /// Whether Workshop's own Gateway is kept there, to switch back to.
        backup: bool,
    },
    /// Workshop's own Gateway is back; `runvil_copy` names the newest copy
    /// of the `.runvil` folder, when there is one.
    SwitchedBack {
        /// The newest copy of the `.runvil` folder.
        runvil_copy: Option<PathBuf>,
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
    /// The person answered no (or Cancel) to `question`; nothing was
    /// changed.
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
    /// The `.runvil` folder could not be copied, so the new Gateway was not
    /// put in; `detail` says why and where the part copied is.
    RunvilCopyFailed {
        /// What happened.
        detail: String,
    },
    /// Putting the new Gateway in failed; `detail` says what, and whether
    /// everything was put back.
    Failed {
        /// What happened.
        detail: String,
    },
    /// Putting Workshop's own Gateway back failed; `detail` says what, and
    /// whether everything was put back.
    SwitchBackFailed {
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
    /// Whether it ended as asked: the new Gateway in place, or Workshop's
    /// own back.
    #[must_use]
    pub fn succeeded(&self) -> bool {
        matches!(
            self,
            Self::Done { .. } | Self::AlreadyInPlace { .. } | Self::SwitchedBack { .. }
        )
    }

    /// The text shown to the person.
    #[must_use]
    pub fn message(&self) -> String {
        match self {
            Self::Done {
                kept_older,
                runvil_copy,
            } => done(kept_older.as_deref(), runvil_copy.as_deref()),
            Self::AlreadyInPlace { folder, backup } => {
                let there = format!(
                    "This new Runvil Gateway {VERSION} is already in {}.",
                    folder.display()
                );
                if *backup {
                    format!("{there} Nothing was changed.")
                } else {
                    format!(
                        "{there} Workshop's own Gateway was not kept there, so there is nothing \
                         to put back; reinstall Runvil to get it back. Nothing was changed."
                    )
                }
            }
            Self::SwitchedBack { runvil_copy } => {
                let back = "Done. Workshop's own Gateway is back; start Workshop as usual. Your \
                     .runvil folder is as the new Gateway left it.";
                match runvil_copy {
                    Some(copy) => format!(
                        "{back} The copy made before the swap is in {}.",
                        copy.display()
                    ),
                    None => back.to_owned(),
                }
            }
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
            Self::StillRunning => "The Runvil Gateway is still running, so nothing was changed. \
                 Right-click the Runvil icon by the clock and choose Quit (and close Workshop), \
                 then run this file again."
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
            Self::RunvilCopyFailed { detail } => format!(
                "Your .runvil folder could not be copied: {detail} The new Gateway was not put \
                 in, and nothing in Runvil or in .runvil was changed."
            ),
            Self::Failed { detail } => format!("The new Gateway could not be put in: {detail}"),
            Self::SwitchBackFailed { detail } => {
                format!("Workshop's own Gateway could not be put back: {detail}")
            }
            Self::Refused { reason } => reason.clone(),
        }
    }
}

/// The "Done" message after a swap.
fn done(kept_older: Option<&Path>, runvil_copy: Option<&Path>) -> String {
    let kept = kept_older.map(|kept| {
        format!(
            "\n\nAn older backup of Workshop's Gateway was kept as {}.",
            kept.display()
        )
    });
    let copy = runvil_copy.map(|copy| {
        format!(
            "\n\nA copy of your .runvil folder, without downloaded models, is in {}.",
            copy.display()
        )
    });
    format!(
        "Done. Start Workshop as usual; it starts the new Gateway by itself.{}{}",
        kept.unwrap_or_default(),
        copy.unwrap_or_default()
    )
}

/// The version and the date the installer's file was made:
/// `0.4.0-dev (built 26 November 2026)` (UTC).
#[must_use]
pub fn build_name(made: OffsetDateTime) -> String {
    format!(
        "{VERSION} (built {} {} {})",
        made.day(),
        made.month(),
        made.year()
    )
}

/// The question asked before anything is changed (step 3); `build` is
/// [`build_name`]'s.
#[must_use]
pub fn put_in_question(folder: &Path, build: &str) -> String {
    format!(
        "Put the new Runvil Gateway {build} into {}? Workshop's own Gateway is kept, and a copy of \
         this file, {SWITCHER}, is kept in that folder so you can switch back or forth at any \
         time.",
        folder.display()
    )
}

/// Run again with this very build in place, and Workshop's own kept.
#[must_use]
pub fn switch_back_question(folder: &Path, build: &str) -> String {
    format!(
        "The new Runvil Gateway {build} is already in {}. Switch back to Workshop's own \
         Gateway?\n\nYes: switch back.\nNo: keep the new Gateway.",
        folder.display()
    )
}

/// Run again with another build in place, and Workshop's own kept.
#[must_use]
pub fn update_or_switch_back_question(folder: &Path, build: &str) -> String {
    format!(
        "Another build of the new Runvil Gateway is in {}.\n\nYes: update it to this build, \
         {build}.\nNo: switch back to Workshop's own Gateway.\nCancel: change nothing.",
        folder.display()
    )
}

/// No Gateway in place, but Workshop's own kept: a run stopped half-way.
#[must_use]
pub fn put_in_or_put_back_question(folder: &Path, build: &str) -> String {
    format!(
        "There is no Gateway in {}, but Workshop's own is kept there as {BACKUP} (an earlier \
         run of this file may have stopped half-way).\n\nYes: put the new Runvil Gateway \
         {build} in.\nNo: put Workshop's own Gateway back.\nCancel: change nothing.",
        folder.display()
    )
}

/// The Gateway or Workshop still runs (step 4); the box's Retry button is
/// "Try again".
#[must_use]
pub fn still_running_question() -> String {
    "The Runvil Gateway is still running. Right-click the Runvil icon by the clock and choose \
     Quit (and close Workshop), then click Retry."
        .to_owned()
}

/// The offer to copy the `.runvil` folder first (question 4).
#[must_use]
pub fn copy_runvil_question(dot_runvil: &Path) -> String {
    format!(
        "Copy your .runvil folder ({}) first? The new Gateway may change files in it that \
         Workshop's own Gateway may not accept after switching back. The copy goes into a new \
         folder beside it, .runvil-backup-<date and time>, without downloaded models, which \
         can be many GB.\n\nYes: copy it, then put the new Gateway in.\nNo: put the new \
         Gateway in without a copy.\nCancel: change nothing.",
        dot_runvil.display()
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
