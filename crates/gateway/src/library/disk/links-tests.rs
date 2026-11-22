//! Links here are judged from their text; the only links made are
//! junctions (no rights needed) inside each test's own folder.

use std::fs;
use std::path::{Path, PathBuf};

use super::{followable, target_allowed};
use crate::library::remove::erase::tests::link_folder;
use crate::llama::scratch::Scratch;

#[test]
fn s2_18_s19_6_a_link_naming_another_computer_is_never_followed() {
    if !cfg!(windows) {
        return;
    }
    let link = Path::new(r"C:\cache\models--a--b\snapshots\1\x.gguf");
    for target in [
        r"\\server\share\x.gguf",
        r"\\?\UNC\server\share\x.gguf",
        r"\??\UNC\server\share\x.gguf",
        "//server/share/x.gguf",
        r"\\?\Volume{0b1e}\x.gguf",
        r"\\.\pipe\x",
    ] {
        assert_eq!(target_allowed(link, Path::new(target)), None, "{target}");
    }
    assert_eq!(
        target_allowed(link, Path::new(r"\\?\C:\blobs\x")),
        Some(PathBuf::from(r"C:\blobs\x"))
    );
    assert_eq!(
        target_allowed(link, Path::new(r"\??\D:\blobs\x")),
        Some(PathBuf::from(r"D:\blobs\x"))
    );
    assert_eq!(
        target_allowed(link, Path::new(r"..\..\blobs\abc")),
        Some(PathBuf::from(r"C:\cache\models--a--b\blobs\abc"))
    );
}

#[test]
fn s2_19_s19_6_a_link_into_a_private_folder_is_never_followed() {
    let scratch = Scratch::new("links-private");
    let link = scratch.join("a").join("b").join("x.gguf");
    // Named only: no such folder is made.
    for target in [
        PathBuf::from("../.unsloth/m.gguf"),
        scratch.join(".UNSLOTH").join("m.gguf"),
        PathBuf::from("../../../.unsloth/m.gguf"),
    ] {
        assert_eq!(target_allowed(&link, &target), None, "{}", target.display());
    }
    assert_eq!(
        target_allowed(&link, Path::new("../blobs/m")),
        Some(scratch.join("a").join("blobs").join("m"))
    );
}

#[test]
fn s19_6_every_link_on_the_way_is_judged_before_it_is_followed() {
    let scratch = Scratch::new("links-on-the-way");
    let real = scratch.join("real");
    fs::create_dir_all(&real).unwrap();
    fs::write(real.join("m.gguf"), b"m").unwrap();
    link_folder(&real, &scratch.join("j"));
    assert!(followable(&scratch.join("j").join("m.gguf")));
    assert!(followable(&real.join("m.gguf")));
    assert!(followable(&scratch.join("missing").join("x.gguf")));
    // A path climbing into a private folder is refused from its text.
    assert!(!followable(
        &scratch.join("j").join("..").join(".unsloth").join("x")
    ));
}
