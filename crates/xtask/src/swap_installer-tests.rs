//! `make` on stand-in files; no release build.

use swap_installer::payload;
use time::OffsetDateTime;

use super::make;

fn gateway() -> Vec<u8> {
    let mut bytes = b"stand-in gateway ".to_vec();
    bytes.extend_from_slice(payload::MARK);
    bytes
}

fn now() -> OffsetDateTime {
    OffsetDateTime::from_unix_timestamp(1_795_000_000).unwrap()
}

#[test]
fn made_file_footer_reads_back_as_valid() {
    let made = make(b"installer program", &gateway(), now(), "x.exe").unwrap();
    let read = payload::parse(&made.file).unwrap();
    assert_eq!(read.bytes(), gateway().as_slice());
    assert_eq!(read.made(), now());
    assert!(made.file.starts_with(b"installer program"));
}

#[test]
fn gateway_without_the_mark_is_refused() {
    let error = make(b"installer", b"workshop's own gateway", now(), "x.exe").unwrap_err();
    assert!(error.contains("mark"), "{error}");
}

#[test]
fn sha256_line_matches_the_file() {
    let made = make(b"installer", &gateway(), now(), "Swap.exe").unwrap();
    let (hex, name) = made.sha256_line.trim_end().split_once("  ").unwrap();
    assert_eq!(name, "Swap.exe");
    let expected = super::hex(&payload::sha256(&made.file));
    assert_eq!(hex, expected);
    assert!(made.sha256_line.ends_with('\n'));
}

#[test]
fn a_relative_target_dir_is_taken_from_the_repo_root() {
    let root = std::path::Path::new("C:\repo");
    assert_eq!(super::target_dir(root, None), root.join("target"));
    assert_eq!(
        super::target_dir(root, Some("out".into())),
        root.join("out")
    );
    let absolute = std::env::temp_dir().join("elsewhere");
    assert_eq!(
        super::target_dir(root, Some(absolute.clone().into())),
        absolute
    );
}

#[test]
fn the_pair_replaces_an_old_one_and_leaves_no_tmp_file() {
    let folder = std::env::temp_dir().join(format!("rgw-xt-swap-{}", std::process::id()));
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("S.exe"), b"old").unwrap();
    std::fs::write(folder.join("S.exe.sha256"), b"old").unwrap();
    let made = make(b"installer", &gateway(), now(), "S.exe").unwrap();
    let exe = super::write_pair(&folder, "S.exe", &made).unwrap();
    assert_eq!(std::fs::read(&exe).unwrap(), made.file);
    assert_eq!(
        std::fs::read_to_string(folder.join("S.exe.sha256")).unwrap(),
        made.sha256_line
    );
    let mut names: Vec<_> = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    assert_eq!(names, ["S.exe", "S.exe.sha256"]);
    std::fs::remove_dir_all(&folder).unwrap();
}
