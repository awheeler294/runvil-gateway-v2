//! S-2.17's checks on a staged `[hf] cache_dir`, in its order, made when a
//! staged edit changes the value: the first that fails is the problem.
//! Nothing is created, and a folder on another computer, a device, a drive
//! with no device now (S-2.18) or in another app's private folder (S-2.19)
//! is refused from its text before anything is looked at. The overlap with
//! the program's own folders (S-2.20, the last check) is made with every
//! staged edit.

use std::ffi::OsString;
use std::path::{Component, Path};

use crate::settings::{network, protected};

/// The setting.
const SETTING: &str = "hf.cache_dir";

/// The problem with the staged cache folder `text`, if any, with `~` read
/// as `home` and the system's variables read through `var`.
pub(crate) fn problem(
    text: &str,
    home: &Path,
    var: &dyn Fn(&str) -> Option<OsString>,
) -> Option<String> {
    let text = text.trim();
    if text.is_empty() {
        return Some("Choose a cache folder.".to_owned());
    }
    if network::is_network_path(text) {
        return Some(
            "A network or device path can't be the Hugging Face cache: only folders on this computer's drives may be named (Windows would contact the computer it names).".to_owned(),
        );
    }
    let path = crate::settings::folders::expand(text, home);
    if !path.is_absolute() {
        return Some("The Hugging Face cache folder must be an absolute path.".to_owned());
    }
    if protected::is_private(&path) {
        return Some(protected::private_problem(SETTING, text));
    }
    let only_root = path
        .components()
        .all(|part| matches!(part, Component::Prefix(_) | Component::RootDir));
    if only_root {
        return Some("Choose a folder inside the filesystem or drive root.".to_owned());
    }
    if protected::system_folder(&path, var).is_some() {
        return Some("System folders cannot be used for model downloads.".to_owned());
    }
    if protected::credential_folder(&path) {
        return Some("Credential or config folders cannot be used for model downloads.".to_owned());
    }
    // From here the disk is looked at: never on a drive with no device now
    // (Windows would reconnect a network drive and sign in to it).
    if network::untouchable(&path) {
        return Some(
            "A network or device path can't be the Hugging Face cache: only folders on this computer's drives may be named (Windows would contact the computer it names).".to_owned(),
        );
    }
    if !path.parent().is_some_and(Path::is_dir) {
        return Some("The parent folder does not exist.".to_owned());
    }
    if path.exists() && !path.is_dir() {
        return Some("The selected cache location is not a folder.".to_owned());
    }
    None
}

#[cfg(test)]
mod tests {
    use std::fs;
    use std::path::Path;

    use super::problem;
    use crate::llama::scratch::Scratch;

    #[test]
    fn s2_17_the_checks_on_a_staged_cache_in_order() {
        let scratch = Scratch::new("stage-hf-cache");
        let home = scratch.path();
        let none = |_: &str| None;
        let check = |text: &str| problem(text, home, &none);
        assert_eq!(check("  ").as_deref(), Some("Choose a cache folder."));
        assert_eq!(
            check("relative/hub").as_deref(),
            Some("The Hugging Face cache folder must be an absolute path.")
        );
        let root = if cfg!(windows) { "C:\\" } else { "/" };
        assert_eq!(
            check(root).as_deref(),
            Some("Choose a folder inside the filesystem or drive root.")
        );
        let credential = home.join(".ssh").join("hub");
        assert_eq!(
            check(&credential.to_string_lossy()).as_deref(),
            Some("Credential or config folders cannot be used for model downloads.")
        );
        let lost = home.join("missing").join("hub");
        assert_eq!(
            check(&lost.to_string_lossy()).as_deref(),
            Some("The parent folder does not exist.")
        );
        let file = home.join("a-file");
        fs::write(&file, "x").unwrap();
        assert_eq!(
            check(&file.to_string_lossy()).as_deref(),
            Some("The selected cache location is not a folder.")
        );
        // A folder not there yet, in a folder that is, is accepted; `~` is
        // the home folder.
        assert_eq!(check(&home.join("hub").to_string_lossy()), None);
        assert_eq!(check("~/hub"), None);
        assert!(!Path::new(&home.join("hub")).exists());
        if cfg!(windows) {
            assert!(
                check(r"\\server\share\hub")
                    .unwrap()
                    .starts_with("A network or device path")
            );
            assert_eq!(
                problem(r"C:\Windows\hub", home, &none).as_deref(),
                Some("System folders cannot be used for model downloads.")
            );
        }
    }
}
