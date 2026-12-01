use super::{Kept, bare_clean_up_with};
use crate::fixture::Fixture;
use crate::web::ts_files;

/// What the check says about page files, as (path, text) pairs, with no kept lines.
fn run(files: &[(&str, &str)]) -> Vec<String> {
    run_kept(files, &[])
}

/// The same, with these kept lines.
fn run_kept(files: &[(&str, &str)], kept: &[Kept]) -> Vec<String> {
    let fixture = Fixture::new("web-cleanup");
    for (path, text) in files {
        fixture.write(path, text);
    }
    let root = fixture.root();
    let all = ts_files(&root.join("web")).unwrap();
    bare_clean_up_with(root, &all, kept)
}

#[test]
fn a_bare_timer_or_page_listener_in_a_screen_fails() {
    for text in [
        "setTimeout(() => {}, 5);\n",
        "const t = setInterval(f, 5);\n",
        "window.addEventListener(\"resize\", f);\n",
        "document.addEventListener(\"keydown\", f);\n",
        "globalThis.addEventListener(\"x\", f);\n",
        "const stop = store.watch(f);\n",
    ] {
        let found = run(&[("web/src/screens/x/a.ts", text)]);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
        assert!(
            found[0].starts_with("web/src/screens/x/a.ts:1:"),
            "{found:?}"
        );
    }
    assert_eq!(
        run(&[("web/src/parts/y/a.ts", "setTimeout(f, 1);\n")]).len(),
        1
    );
}

#[test]
fn element_listeners_the_helper_and_other_folders_pass() {
    let text = "button.addEventListener(\"click\", f);\n\
                cleanup.watch(store, f);\n\
                let t: ReturnType<typeof setTimeout> | undefined;\n\
                // setTimeout(f, 1); window.addEventListener(\"x\", f);\n\
                const s = \"store.watch(f)\";\n";
    assert_eq!(
        run(&[("web/src/screens/x/a.ts", text)]),
        Vec::<String>::new()
    );
    let bare = "setTimeout(f, 1);\nstore.watch(f);\n";
    assert_eq!(
        run(&[("web/src/core/cleanup.ts", bare)]),
        Vec::<String>::new()
    );
    assert_eq!(
        run(&[("web/src/services/a.ts", bare)]),
        Vec::<String>::new()
    );
    assert_eq!(
        run(&[("web/src/screens/x/a.test.ts", bare)]),
        Vec::<String>::new()
    );
}

#[test]
fn timers_and_listeners_on_other_global_names_fail() {
    for text in [
        "window.setTimeout(f, 1);\n",
        "globalThis.setInterval(f, 1);\n",
        "self.setTimeout(f, 1);\n",
        "self.addEventListener(\"x\", f);\n",
        "document.body.addEventListener(\"x\", f);\n",
        "store?.watch(f);\n",
    ] {
        let found = run(&[("web/src/screens/x/a.ts", text)]);
        assert_eq!(found.len(), 1, "{text}: {found:?}");
    }
    let fine = "el.body.addEventListener(\"x\", f);\ncleanup.watch(s, f);\n";
    assert_eq!(
        run(&[("web/src/screens/x/a.ts", fine)]),
        Vec::<String>::new()
    );
}

const ONE: Kept = ("web/src/parts/p/a.ts", "setTimeout(f, 1);", "test");

#[test]
fn a_kept_line_passes_wherever_it_sits_in_its_file() {
    let text = "\n\n  setTimeout(f, 1);\n";
    assert_eq!(
        run_kept(&[("web/src/parts/p/a.ts", text)], &[ONE]),
        Vec::<String>::new()
    );
    let elsewhere = run_kept(&[("web/src/parts/q/a.ts", text)], &[ONE]);
    assert_eq!(elsewhere.len(), 2, "{elsewhere:?}");
}

#[test]
fn a_kept_line_matches_once_only() {
    let twice = "setTimeout(f, 1);\n  setTimeout(f, 1);\n";
    let found = run_kept(&[("web/src/parts/p/a.ts", twice)], &[ONE]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].starts_with("web/src/parts/p/a.ts:2:"), "{found:?}");
}

#[test]
fn a_kept_line_that_matches_nothing_is_an_error() {
    let found = run_kept(&[("web/src/parts/p/a.ts", "const x = 1;\n")], &[ONE]);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("kept line no longer found"), "{found:?}");
    let missing = run_kept(&[("web/src/core/x.ts", "const y = 1;\n")], &[ONE]);
    assert_eq!(missing.len(), 1, "{missing:?}");
}
