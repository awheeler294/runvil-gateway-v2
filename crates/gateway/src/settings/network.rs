//! S-2.18: paths that name another computer or a device, judged from
//! their text (and Windows' own table of drives) before any file call.

use std::path::Path;

/// Whether the path written `text` names another computer or a device
/// (S-2.18): on Windows, after surrounding spaces, two `\` or `/` in any
/// mix, or `\??\`; or a drive letter that Windows' own table of drives
/// says is another computer's, such as a mapped network drive
/// ([`crate::library::browse::drives`]). Judged from the text and that
/// table alone, so nothing is contacted.
pub(crate) fn is_network_path(text: &str) -> bool {
    let text = text.trim();
    cfg!(windows)
        && (text.starts_with(r"\??\")
            || text
                .get(..2)
                .is_some_and(|start| start.chars().all(|c| c == '\\' || c == '/'))
            || crate::library::browse::drives::on_another_computer(Path::new(text)))
}

/// S-2.18's refusal of the network or device path `path` named by `setting`.
pub(crate) fn network_path_problem(setting: &str, path: &Path) -> String {
    format!(
        "{setting} ({}) is a network or device path; only files and folders on this computer's drives may be named (Windows would contact the computer it names)",
        path.display()
    )
}

/// The most bytes read from `.env` or the settings file, at start-up and
/// for the settings routes: 1 MiB.
pub(crate) const READ_CAP: usize = 1 << 20;

/// Whether `path` must never be touched: it names another computer or a
/// device (S-2.18), or its drive letter has no device now (a network drive
/// not connected, which Windows would reconnect and sign in to).
pub(crate) fn untouchable(path: &Path) -> bool {
    is_network_path(&path.to_string_lossy()) || crate::library::browse::drives::without_device(path)
}

/// The text of the file at `path`, read only when it may be touched
/// ([`untouchable`]) and holds at most [`READ_CAP`] bytes; else why not.
pub(crate) fn read_capped(path: &Path) -> std::io::Result<String> {
    use std::io::{Error, ErrorKind, Read as _};
    if untouchable(path) {
        return Err(Error::new(
            ErrorKind::PermissionDenied,
            "a network or device path, or a drive with no device now, is never read",
        ));
    }
    let mut bytes = Vec::new();
    std::fs::File::open(path)?
        .take(u64::try_from(READ_CAP).unwrap_or(u64::MAX) + 1)
        .read_to_end(&mut bytes)?;
    if bytes.len() > READ_CAP {
        return Err(Error::new(
            ErrorKind::InvalidData,
            "the file is larger than 1 MiB",
        ));
    }
    String::from_utf8(bytes).map_err(|_| Error::new(ErrorKind::InvalidData, "not UTF-8 text"))
}

/// S-2.18 for the settings file `path`, judged before anything at it or
/// beside it is touched: on another computer or a device the start stops
/// with S-2.18's message, inside another app's private folder with
/// S-2.19's (judged from the text); on a drive letter with no device now (a network
/// drive not connected) there is no file there, and nothing is touched.
pub(crate) fn settings_file_place(path: &Path) -> Result<(), super::SettingsError> {
    if is_network_path(&path.to_string_lossy()) {
        return Err(super::SettingsError::Refused(network_path_problem(
            "the settings file",
            path,
        )));
    }
    if super::protected::is_private(path) {
        return Err(super::SettingsError::Refused(
            super::protected::private_problem("the settings file", &path.display().to_string()),
        ));
    }
    if crate::library::browse::drives::without_device(path) {
        return Err(super::SettingsError::Read {
            path: path.to_path_buf(),
            source: std::io::Error::new(std::io::ErrorKind::NotFound, "Path does not exist"),
        });
    }
    Ok(())
}

#[cfg(test)]
#[path = "network-tests.rs"]
mod tests;
