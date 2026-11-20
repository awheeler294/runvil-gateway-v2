use std::collections::BTreeMap;

use super::{check, differences, tree};
use crate::fixture::Fixture;

fn files(entries: &[(&str, &str)]) -> BTreeMap<String, Vec<u8>> {
    entries
        .iter()
        .map(|(name, text)| ((*name).to_owned(), text.as_bytes().to_vec()))
        .collect()
}

#[test]
fn a_fresh_build_equal_to_dist_passes() {
    let both = files(&[("app.js", "a"), ("icons/i.png", "i")]);
    assert_eq!(differences(&both, &both), Vec::<String>::new());
}

#[test]
fn missing_changed_and_extra_files_are_reported() {
    let committed = files(&[("app.js", "old"), ("index.html", "h"), ("stale.js", "s")]);
    let fresh = files(&[("app.css", "c"), ("app.js", "new"), ("index.html", "h")]);
    let found = differences(&committed, &fresh);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0].starts_with("web/dist/app.css is missing"),
        "{found:?}"
    );
    assert!(found[1].starts_with("web/dist/app.js differs"), "{found:?}");
    assert!(
        found[2].starts_with("web/dist/stale.js is not made by the build"),
        "{found:?}"
    );
}

#[test]
fn trees_are_read_with_forward_slashes() {
    let fixture = Fixture::new("web-dist-tree");
    fixture.write("d/app.js", "a").write("d/icons/i.png", "i");
    let found = tree(&fixture.root().join("d")).unwrap();
    assert_eq!(found, files(&[("app.js", "a"), ("icons/i.png", "i")]));
}

#[test]
fn without_node_modules_the_check_says_so_and_leaves_no_folder() {
    let fixture = Fixture::new("web-dist-no-modules");
    fixture.write("web/dist/app.js", "a");
    let found = check(fixture.root());
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("run `npm ci` in web first"), "{found:?}");
    let scratch = std::env::temp_dir().join(format!("rgw-web-check-{}", std::process::id()));
    assert!(!scratch.exists());
}
