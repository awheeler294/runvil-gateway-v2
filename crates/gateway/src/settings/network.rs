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
