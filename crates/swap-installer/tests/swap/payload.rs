//! The Gateway at the end of the installer's file (decision 498) and the
//! mark (decision 499).

use swap_installer::payload::{self, Damaged, END, FOOTER, MARK};

use crate::support::{made, ours};

fn installer(gateway: &[u8]) -> Vec<u8> {
    crate::support::append(b"stand-in installer program", gateway)
}

#[test]
fn a_good_gateway_is_read_back_with_its_checksum() {
    let gateway = ours("build 1");
    let file = installer(&gateway);
    assert_eq!(file.len(), 26 + gateway.len() + FOOTER);
    assert!(file.ends_with(&END));
    let read = payload::parse(&file).unwrap();
    assert_eq!(read.bytes(), gateway.as_slice());
    assert_eq!(read.sha256(), payload::sha256(&gateway));
}

#[test]
fn the_checksum_is_sha256() {
    // SHA-256 of "abc" (FIPS 180-2's example).
    let expected = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";
    let hex: String = payload::sha256(b"abc")
        .iter()
        .flat_map(|byte| {
            let digits = b"0123456789abcdef";
            [byte >> 4, byte & 0x0f].map(|digit| char::from(digits[usize::from(digit)]))
        })
        .collect();
    assert_eq!(hex, expected);
}

#[test]
fn a_changed_byte_is_refused_as_damaged() {
    let mut file = installer(&ours("build 1"));
    let middle = 26 + 5;
    file[middle] ^= 0x01;
    assert!(matches!(payload::parse(&file), Err(Damaged(_))));
}

#[test]
fn a_file_without_a_gateway_is_refused_as_damaged() {
    assert!(payload::parse(b"stand-in installer program").is_err());
    assert!(payload::parse(b"").is_err());
    assert!(payload::parse(&END).is_err());
}

#[test]
fn a_length_beyond_the_file_is_refused_as_damaged() {
    let mut file = installer(&ours("build 1"));
    let length_at = file.len() - 16 - 8;
    file[length_at..length_at + 8].copy_from_slice(&u64::MAX.to_le_bytes());
    assert!(payload::parse(&file).is_err());
}

#[test]
fn a_gateway_without_the_mark_is_refused_as_damaged() {
    let file = installer(b"Workshop's own Gateway 0.3.1");
    let refused = payload::parse(&file).unwrap_err();
    assert!(refused.0.contains("mark"), "{refused:?}");
}

#[test]
fn the_mark_is_found_anywhere_in_a_file() {
    assert!(payload::carries_mark(MARK));
    assert!(payload::carries_mark(&ours("x")));
    assert!(!payload::carries_mark(&MARK[1..]));
    assert!(!payload::carries_mark(b""));
}

#[test]
fn the_new_gateway_carries_the_same_mark() {
    // Both sources, read as text: the mark the Gateway carries and the one
    // the installer looks for are the same single byte-string literal.
    let literal = |source: &str, name: &str| -> String {
        let at = source.find(name).unwrap_or_else(|| panic!("no {name}"));
        let rest = &source[at..];
        let start = rest.find("b\"").unwrap() + 2;
        let end = start + rest[start..].find('"').unwrap();
        rest[start..end].to_owned()
    };
    let gateway = literal(
        include_str!("../../../gateway/src/main.rs"),
        "static SWAP_MARK",
    );
    let installer = literal(include_str!("../../src/payload.rs"), "pub const MARK");
    assert_eq!(gateway, installer);
    assert_eq!(gateway.as_bytes(), MARK);
    assert!(gateway.len() >= 40, "the mark is long enough to be unique");
}

#[test]
fn a_missing_installer_file_is_refused_as_damaged() {
    let missing = std::env::temp_dir().join("rgw-swap-no-such-installer.exe");
    assert!(payload::read(&missing).is_err());
}

#[test]
fn the_date_the_file_was_made_is_read_back() {
    let read = payload::parse(&installer(&ours("build 1"))).unwrap();
    assert_eq!(read.made(), made());
    // The footer of this format ends with its own end mark.
    assert_eq!(&END, b"RUNVIL-SWAP-GW02");
    assert_eq!(FOOTER, 8 + 32 + 8 + 16);
}

#[test]
fn a_file_of_the_first_format_is_refused_as_damaged() {
    // 16.30's footer had no date and ended with GW01.
    let gateway = ours("build 1");
    let mut file = b"stand-in installer program".to_vec();
    file.extend_from_slice(&gateway);
    file.extend_from_slice(&payload::sha256(&gateway));
    file.extend_from_slice(&(gateway.len() as u64).to_le_bytes());
    file.extend_from_slice(b"RUNVIL-SWAP-GW01");
    assert!(payload::parse(&file).is_err());
}

#[test]
fn the_question_names_the_version_and_the_date_it_was_made() {
    let build = swap_installer::messages::build_name(made());
    assert_eq!(
        build,
        format!("{} (built 27 November 2026)", env!("CARGO_PKG_VERSION"))
    );
}
