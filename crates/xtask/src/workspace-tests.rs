use super::{crates, has_section, rust_files, shown, value};
use crate::fixture::Fixture;

const MANIFEST: &str = r#"
[package]
name = "demo" # the name
version.workspace = true

[lib]
doctest = false

[lints]
workspace = true
"#;

#[test]
fn values_are_read_from_their_own_table() {
    assert_eq!(value(MANIFEST, "package", "name").as_deref(), Some("demo"));
    assert_eq!(value(MANIFEST, "lib", "doctest").as_deref(), Some("false"));
    assert_eq!(
        value(MANIFEST, "lints", "workspace").as_deref(),
        Some("true")
    );
    assert_eq!(value(MANIFEST, "package", "workspace"), None);
    assert!(has_section(MANIFEST, "lib"));
    assert!(!has_section(MANIFEST, "bin"));
}

#[test]
fn crates_and_rust_files_are_found() {
    let fixture = Fixture::new("find");
    fixture
        .write("crates/b/Cargo.toml", "[package]\nname = \"bee\"\n")
        .write("crates/a/Cargo.toml", "[package]\nname = \"ant\"\n")
        .write("crates/a/src/main.rs", "fn main() {}\n")
        .write("crates/a/src/deep/x.rs", "\n")
        .write("crates/a/target/skip.rs", "\n")
        .write("crates/a/.hidden/skip.rs", "\n")
        .write("crates/a/notes.txt", "\n")
        .write("crates/no-manifest/src/lib.rs", "\n");
    let found = crates(fixture.root()).unwrap();
    let names: Vec<&str> = found.iter().map(|c| c.name.as_str()).collect();
    assert_eq!(names, ["ant", "bee"]);
    let files = rust_files(&fixture.root().join("crates").join("a")).unwrap();
    let files: Vec<String> = files.iter().map(|f| shown(fixture.root(), f)).collect();
    assert_eq!(files, ["crates/a/src/deep/x.rs", "crates/a/src/main.rs"]);
}
