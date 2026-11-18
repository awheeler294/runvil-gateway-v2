use std::fs;
use std::io::Write as _;
use std::path::Path;

use super::unpack;
use crate::llama::scratch::Scratch;

/// Writes a deflated zip at `path` holding `entries` (name, bytes; a name
/// ending in `/` is a folder).
pub(crate) fn write_zip(path: &Path, entries: &[(&str, &[u8])]) {
    let mut writer = zip::ZipWriter::new(fs::File::create(path).unwrap());
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    for (name, bytes) in entries {
        if let Some(folder) = name.strip_suffix('/') {
            writer.add_directory(folder, options).unwrap();
        } else {
            writer.start_file(*name, options).unwrap();
            writer.write_all(bytes).unwrap();
        }
    }
    writer.finish().unwrap();
}

#[test]
fn s13_12_unpacks_into_an_emptied_staging_folder() {
    let dir = Scratch::new("unpack");
    let archive = dir.join("build.zip");
    write_zip(
        &archive,
        &[
            ("llama-server.exe", b"program"),
            ("lib/", b""),
            ("lib/ggml-vulkan.dll", b"library"),
        ],
    );
    let staging = dir.join("staging");
    fs::create_dir(&staging).unwrap();
    fs::write(staging.join("leftover"), b"old").unwrap();
    unpack(&archive, &staging).unwrap();
    assert_eq!(
        fs::read(staging.join("llama-server.exe")).unwrap(),
        b"program"
    );
    assert_eq!(
        fs::read(staging.join("lib").join("ggml-vulkan.dll")).unwrap(),
        b"library"
    );
    assert!(!staging.join("leftover").exists());
}

#[test]
fn s13_12_an_entry_landing_outside_the_staging_folder_is_refused() {
    let dir = Scratch::new("escape");
    let archive = dir.join("build.zip");
    write_zip(&archive, &[("../escaped.txt", b"x")]);
    let staging = dir.join("staging");
    let error = unpack(&archive, &staging).unwrap_err();
    assert!(
        error.starts_with("unpacking build.zip failed (the entry \"../escaped.txt\" would land outside the staging folder")
            && !dir.join("escaped.txt").exists(),
        "{error}"
    );
}

#[test]
fn s13_12_a_broken_archive_fails_the_unpacking() {
    let dir = Scratch::new("broken");
    let archive = dir.join("build.zip");
    fs::write(&archive, b"not a zip").unwrap();
    let error = unpack(&archive, &dir.join("staging")).unwrap_err();
    assert!(error.starts_with("unpacking build.zip failed ("), "{error}");
}

#[test]
fn s13_12_absolute_rooted_drive_and_parent_names_are_refused() {
    for name in [
        "/abs.txt",
        r"\rooted.txt",
        "C:/drive.txt",
        "C:drive.txt",
        r"c:\drive.txt",
        "a/../../up.txt",
        r"a\..\..\up.txt",
        "a/../b.txt",
    ] {
        let dir = Scratch::new("names");
        let archive = dir.join("build.zip");
        write_zip(&archive, &[(name, b"x")]);
        let staging = dir.join("staging");
        let error = unpack(&archive, &staging).unwrap_err();
        assert!(
            error.contains("would land outside the staging folder"),
            "{name}: {error}"
        );
        let left: Vec<_> = fs::read_dir(&staging).unwrap().collect();
        assert!(left.is_empty(), "{name}: {left:?}");
    }
}
