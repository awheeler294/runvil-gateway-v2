use super::{allowed_licenses, license_allowed, lock_problems, manifest_problems};

const DENY: &str = "[graph]\nallow = [\"Nope\"]\n\n[licenses]\n# The list.\nallow = [\n    \"MIT\",\n    \"Apache-2.0\", # a comment\n    \"Apache-2.0 WITH LLVM-exception\",\n]\nconfidence-threshold = 0.8\n\n[licenses.private]\nignore = true\n";

fn allowed() -> Vec<String> {
    allowed_licenses(DENY).unwrap()
}

#[test]
fn the_allow_list_is_read_from_deny_toml() {
    assert_eq!(
        allowed(),
        ["MIT", "Apache-2.0", "Apache-2.0 WITH LLVM-exception"]
    );
    assert!(allowed_licenses("[licenses]\nother = 1\n").is_err());
}

#[test]
fn spdx_expressions_are_judged_as_a_whole() {
    let allowed = allowed();
    let judge = |expression: &str| license_allowed(expression, &allowed);
    assert_eq!(judge("MIT"), Ok(true));
    assert_eq!(judge("(MIT OR GPL-3.0)"), Ok(true));
    assert_eq!(judge("MIT AND GPL-3.0"), Ok(false));
    assert_eq!(judge("GPL-3.0 OR (MIT AND Apache-2.0)"), Ok(true));
    assert_eq!(judge("Apache-2.0 WITH LLVM-exception"), Ok(true));
    assert_eq!(judge("MIT WITH Some-exception"), Ok(false));
    assert_eq!(judge("Artistic-2.0"), Ok(false));
    assert_eq!(
        judge("SEE LICENSE IN LICENSE"),
        Err("unexpected words at the end".to_owned())
    );
    assert!(judge("(MIT").is_err());
    assert!(judge("").is_err());
}

fn lock(packages: &str) -> String {
    format!(
        "{{\"name\": \"x\", \"lockfileVersion\": 3, \"packages\": {{\"\": {{\"name\": \"x\", \"license\": \"BSL-1.0\"}}{packages}}}}}"
    )
}

#[test]
fn every_package_in_the_lockfile_is_checked() {
    let good = lock(
        ", \"node_modules/a\": {\"version\": \"1.0.0\", \"resolved\": \"https://registry.npmjs.org/a/-/a-1.0.0.tgz\", \"license\": \"MIT\"}\
         , \"node_modules/a/node_modules/@s/b\": {\"version\": \"2.0.0\", \"resolved\": \"https://registry.npmjs.org/@s/b/-/b-2.0.0.tgz\", \"license\": {\"type\": \"Apache-2.0\"}}",
    );
    assert_eq!(lock_problems(&good, &allowed()), Vec::<String>::new());

    let bad = lock(
        ", \"node_modules/gpl\": {\"version\": \"1.0.0\", \"resolved\": \"https://registry.npmjs.org/gpl/-/gpl-1.0.0.tgz\", \"license\": \"GPL-3.0\"}\
         , \"node_modules/none\": {\"version\": \"1.0.0\", \"resolved\": \"https://registry.npmjs.org/none/-/none-1.0.0.tgz\"}\
         , \"node_modules/git\": {\"version\": \"1.0.0\", \"resolved\": \"git+https://example.com/git.git\", \"license\": \"MIT\"}",
    );
    let found = lock_problems(&bad, &allowed());
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0].contains("git@1.0.0 does not come from"),
        "{found:?}"
    );
    assert!(
        found[1].contains("gpl@1.0.0 has the license \"GPL-3.0\""),
        "{found:?}"
    );
    assert!(
        found[2].contains("none@1.0.0 names no license"),
        "{found:?}"
    );

    assert!(lock_problems("{}", &allowed())[0].contains("no `packages`"));
    assert!(lock_problems("not json", &allowed())[0].contains("not JSON"));
}

#[test]
fn package_json_versions_must_be_exact() {
    let manifest = "{\"devDependencies\": {\"a\": \"1.2.3\", \"b\": \"^1.2.3\", \"c\": \"7.0.0-rc.1\", \"d\": \"latest\"}, \"dependencies\": {\"e\": \"~2.0.0\"}}";
    let found = manifest_problems(manifest);
    assert_eq!(found.len(), 3, "{found:?}");
    assert!(
        found[0].contains("e \"~2.0.0\" in dependencies"),
        "{found:?}"
    );
    assert!(found[1].contains("b \"^1.2.3\""), "{found:?}");
    assert!(found[2].contains("d \"latest\""), "{found:?}");
}
