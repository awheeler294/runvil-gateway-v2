//! `cargo xtask get-file <Drive link>` (milestone 22.4): makes the one file
//! the owner sends, `target\share\GET-NEW-GATEWAY.cmd`. It is the kit's
//! `GET-NEW-GATEWAY.cmd` with the download address of the shared Google
//! Drive file filled in. The link must be a Drive file link; only its file
//! id is used.

use std::path::Path;

use crate::swap_installer::target_dir;

/// The place in the file where the download address goes.
const PLACEHOLDER: &str = "@@DOWNLOAD_ADDRESS@@";
/// Where the Drive file links start.
const DRIVE: &str = "https://drive.google.com/";

/// The file id in a Drive file link (`.../file/d/<id>/view...` or
/// `.../open?id=<id>`).
///
/// # Errors
///
/// A plain sentence when the link is not one of those or the id has
/// anything but letters, digits, `-` and `_`.
pub(crate) fn file_id(link: &str) -> Result<String, String> {
    let refused = || {
        format!(
            "{link:?} is not a Google Drive file link; use one like {DRIVE}file/d/<id>/view or {DRIVE}open?id=<id>"
        )
    };
    let rest = link.strip_prefix(DRIVE).ok_or_else(refused)?;
    let id = if let Some(after) = rest.strip_prefix("file/d/") {
        after.split(['/', '?', '#']).next().unwrap_or_default()
    } else if let Some(query) = rest.strip_prefix("open?") {
        let query = query.split('#').next().unwrap_or_default();
        query
            .split('&')
            .find_map(|part| part.strip_prefix("id="))
            .unwrap_or_default()
    } else {
        ""
    };
    let clean = |c: char| c.is_ascii_alphanumeric() || c == '-' || c == '_';
    if id.is_empty() || !id.chars().all(clean) {
        return Err(refused());
    }
    Ok(id.to_owned())
}

/// The file's text from `template` with the download address for `link`.
///
/// # Errors
///
/// A plain sentence when the link is refused or the template has no place
/// for the address.
pub(crate) fn make(template: &str, link: &str) -> Result<String, String> {
    let id = file_id(link)?;
    if template.matches(PLACEHOLDER).count() != 1 {
        return Err(format!("the template must hold {PLACEHOLDER} exactly once"));
    }
    let address = format!("https://drive.google.com/uc?export=download&id={id}");
    Ok(template.replace(PLACEHOLDER, &address))
}

/// Writes `target\share\GET-NEW-GATEWAY.cmd` for `link`.
///
/// # Errors
///
/// A plain sentence when the link is refused or a file step fails.
pub(crate) fn run(root: &Path, link: &str) -> Result<String, String> {
    let source = root.join("crates/xtask/share-kit/GET-NEW-GATEWAY.cmd");
    let template = std::fs::read_to_string(&source)
        .map_err(|error| format!("cannot read {}: {error}", source.display()))?;
    let text = make(&template, link)?;
    let folder = target_dir(root, std::env::var_os("CARGO_TARGET_DIR")).join("share");
    std::fs::create_dir_all(&folder)
        .map_err(|error| format!("cannot make {}: {error}", folder.display()))?;
    let file = folder.join("GET-NEW-GATEWAY.cmd");
    std::fs::write(&file, text)
        .map_err(|error| format!("cannot write {}: {error}", file.display()))?;
    Ok(format!("made {}", file.display()))
}

#[cfg(test)]
#[path = "get_file-server.rs"]
mod server;

#[cfg(test)]
#[path = "get_file-tests.rs"]
mod tests;
