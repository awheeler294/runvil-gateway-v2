use super::{guarded_specs, runners, test_files_run};
use crate::fixture::Fixture;
use crate::web::ts_files;

const PACKAGE: &str = "{ \"scripts\": { \"test:unit\": \"node --test \\\"tests/**/*.test.ts\\\" \\\"src/**/*.test.ts\\\"\" } }\n";
const CONFIG: &str = "import { defineConfig } from \"@playwright/test\";\nexport default defineConfig({ testDir: \"tests\", testMatch: \"**/*.spec.ts\" });\n";
const HOOK: &str = "run npm run test:unit\n";
const SPEC: &str = "import type { Page } from \"@playwright/test\";\nimport { expect, test } from \"./harness/fixtures.ts\";\ntest(\"a\", () => {});\n";

/// Browser and Node tests that keep every rule.
fn good_tests(fixture: &Fixture) -> &Fixture {
    fixture
        .write("web/package.json", PACKAGE)
        .write("web/playwright.config.ts", CONFIG)
        .write(".githooks/pre-push", HOOK)
        .write(
            "web/tests/harness/fixtures.ts",
            "import { test as base, expect } from \"@playwright/test\";\nexport const test = base;\nexport { expect };\n",
        )
        .write(
            "web/tests/harness/open.ts",
            "import type { Frame } from \"@playwright/test\";\nimport { expect } from \"./fixtures.ts\";\n",
        )
        .write("web/tests/a.spec.ts", SPEC)
        .write("web/tests/sub/b.spec.ts", "import { test } from \"../harness/fixtures.ts\";\n")
        .write(
            "web/tests/c.test.ts",
            "import { test } from \"node:test\";\nimport { x } from \"./harness/checks.ts\";\n",
        )
        .write("web/src/core/mode.ts", "export const a = 1;\n")
}

fn run(fixture: &Fixture) -> Vec<String> {
    let root = fixture.root();
    let web = root.join("web");
    let files = ts_files(&web).unwrap();
    let mut problems = guarded_specs(root, &web, &files);
    problems.extend(test_files_run(root, &web).unwrap());
    problems.extend(runners(root));
    problems
}

#[test]
fn tests_that_keep_every_rule_pass() {
    let fixture = Fixture::new("web-specs-good");
    good_tests(&fixture);
    assert_eq!(run(&fixture), Vec::<String>::new());
}

#[test]
fn a_browser_test_taking_playwright_itself_fails() {
    let fixture = Fixture::new("web-specs-bypass");
    good_tests(&fixture)
        .write(
            "web/tests/registry.spec.ts",
            "import { expect, test } from \"@playwright/test\";\n",
        )
        .write(
            "web/tests/d.spec.ts",
            "import { test } from \"./harness/fixtures.ts\";\nconst p: import(\"@playwright/test\").Page = x;\nimport \"playwright-core\";\nconst c = require(\"playwright\");\nexport { expect as e } from \"@playwright/test\";\n",
        )
        .write(
            "web/tests/harness/open.ts",
            "import { type Frame, expect } from \"@playwright/test\";\n",
        );
    let found = run(&fixture);
    assert_eq!(found.len(), 7, "{found:?}");
    assert!(
        found[0].starts_with("web/tests/d.spec.ts:2: imports \"@playwright/test\""),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("web/tests/d.spec.ts:3: imports \"playwright-core\""),
        "{found:?}"
    );
    assert!(
        found[2].starts_with("web/tests/d.spec.ts:4: imports \"playwright\""),
        "{found:?}"
    );
    assert!(
        found[3].starts_with("web/tests/d.spec.ts:5: imports \"@playwright/test\""),
        "{found:?}"
    );
    assert!(
        found[4].starts_with("web/tests/harness/open.ts:1: imports \"@playwright/test\""),
        "{found:?}"
    );
    assert!(
        found[5].starts_with("web/tests/registry.spec.ts:1: imports \"@playwright/test\""),
        "{found:?}"
    );
    assert!(
        found[6].starts_with("web/tests/registry.spec.ts: a browser test file must take `test` from the guarded fixtures"),
        "{found:?}"
    );
}

#[test]
fn an_expected_failure_in_a_browser_test_fails() {
    let fixture = Fixture::new("web-specs-fail");
    good_tests(&fixture).write(
        "web/tests/e.spec.ts",
        "import { test } from \"./harness/fixtures.ts\";\ntest(\"x\", () => {\n  test.fail();\n});\ntest.fail(\"y\", () => {});\n",
    );
    let found = run(&fixture);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].starts_with("web/tests/e.spec.ts:3: test.fail"),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("web/tests/e.spec.ts:5: test.fail"),
        "{found:?}"
    );
}

#[test]
fn a_test_file_no_runner_runs_fails() {
    let fixture = Fixture::new("web-specs-unrun");
    good_tests(&fixture)
        .write(
            "web/src/core/odd.test.ts",
            "import { test } from \"node:test\";\n",
        )
        .write("web/tests/f.spec.mts.txt", "")
        .write("web/tests/g.tests.ts", "")
        .write(
            "web/h.spec.ts",
            "import { test } from \"./tests/harness/fixtures.ts\";\n",
        )
        .write("web/node_modules/x/y.test.ts", "")
        .write(
            "web/tests/i.test.ts",
            "import { test } from \"./harness/fixtures.ts\";\n",
        );
    let found = run(&fixture);
    assert_eq!(found.len(), 5, "{found:?}");
    assert!(
        found[0]
            .starts_with("web/tests/i.test.ts:1: a Node test must not use the browser fixtures"),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("web/h.spec.ts is a test file no runner runs"),
        "{found:?}"
    );
    assert!(
        found[2].starts_with("web/src/core/odd.test.ts is a test file no runner runs"),
        "{found:?}"
    );
    assert!(
        found[3].starts_with("web/tests/f.spec.mts.txt is a test file no runner runs"),
        "{found:?}"
    );
    assert!(
        found[4].starts_with("web/tests/g.tests.ts is a test file no runner runs"),
        "{found:?}"
    );
}

#[test]
fn runners_that_skip_some_test_files_fail() {
    let fixture = Fixture::new("web-specs-runners");
    good_tests(&fixture)
        .write(
            "web/package.json",
            "{ \"scripts\": { \"test:profile\": \"node --test tests/harness/x.test.ts\" } }\n",
        )
        .write(
            "web/playwright.config.ts",
            "export default defineConfig({ testDir: \"tests/sub\" });\n",
        )
        .write(".githooks/pre-push", "run npm run typecheck\n");
    let found = run(&fixture);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found[0].starts_with("web/package.json does not run every Node test"),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("web/playwright.config.ts does not keep testDir"),
        "{found:?}"
    );
    assert!(
        found[2].starts_with("web/playwright.config.ts does not keep testMatch"),
        "{found:?}"
    );
    assert!(
        found[3].starts_with(".githooks/pre-push does not run the Node tests"),
        "{found:?}"
    );
}

#[test]
fn a_spec_starting_chrome_another_way_or_overriding_the_fixtures_fails() {
    let fixture = Fixture::new("web-specs-start");
    good_tests(&fixture).write(
        "web/tests/j.spec.ts",
        "import { test } from \"./harness/fixtures.ts\";
         test(\"a\", async ({ browser }) => {});
         test(\"b\", async ({ playwright }) => { await playwright.chromium.launch(); });
         const other = test.extend({});
         test.use({ headless: false });
         test(\"c\", async ({ page }) => { await page.pause(); });
         const x = browserType.launchPersistentContext(\"d\");
         const y = chromium.connectOverCDP(\"e\");
",
    );
    let found = run(&fixture);
    let expected = [
        (2, "browser"),
        (3, "playwright"),
        (3, "playwright"),
        (3, "chromium"),
        (3, "launch"),
        (4, "extend"),
        (5, "use"),
        (6, "pause"),
        (7, "browserType"),
        (7, "launchPersistentContext"),
        (8, "chromium"),
        (8, "connectOverCDP"),
    ];
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (problem, (line, word)) in found.iter().zip(expected) {
        assert!(
            problem.starts_with(&format!("web/tests/j.spec.ts:{line}: `{word}`")),
            "{found:?}"
        );
    }
}

#[test]
fn the_page_and_its_scripts_never_use_playwright() {
    let fixture = Fixture::new("web-specs-src");
    good_tests(&fixture)
        .write(
            "web/src/core/x.ts",
            "import type { Page } from \"@playwright/test\";
",
        )
        .write(
            "web/build.ts",
            "import { chromium } from \"playwright\";
",
        )
        .write(
            "web/test.ts",
            "const b = await launch();
",
        );
    let found = run(&fixture);
    assert_eq!(found.len(), 4, "{found:?}");
    assert!(
        found[0].starts_with("web/build.ts:1: imports \"playwright\""),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("web/build.ts:1: `chromium`"),
        "{found:?}"
    );
    assert!(
        found[2].starts_with("web/src/core/x.ts:1: imports \"@playwright/test\""),
        "{found:?}"
    );
    assert!(found[3].starts_with("web/test.ts:1: `launch`"), "{found:?}");
}

#[test]
fn a_test_file_importing_from_outside_tests_and_src_fails() {
    let fixture = Fixture::new("web-specs-outside");
    good_tests(&fixture).write(
        "web/tests/k.spec.ts",
        "import { test } from \"./harness/fixtures.ts\";
import \"../build.ts\";
import { x } from \"../../crates/x.ts\";
import { y } from \"esbuild\";
import { z } from \"../src/core/mode.ts\";
",
    );
    let found = run(&fixture);
    assert_eq!(found.len(), 3, "{found:?}");
    for (problem, line) in found.iter().zip([2, 3, 4]) {
        assert!(
            problem.starts_with(&format!("web/tests/k.spec.ts:{line}: imports")),
            "{found:?}"
        );
        assert!(
            problem.contains("outside web/tests and web/src"),
            "{found:?}"
        );
    }
}

#[test]
fn a_node_test_reaching_the_fixtures_through_a_helper_fails() {
    let fixture = Fixture::new("web-specs-reach");
    good_tests(&fixture)
        .write(
            "web/tests/harness/helper.ts",
            "import { expect } from \"./open.ts\";
",
        )
        .write(
            "web/tests/l.test.ts",
            "import { test } from \"node:test\";
import { h } from \"./harness/helper.ts\";
",
        );
    let found = run(&fixture);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(
        found[0]
            .starts_with("web/tests/l.test.ts:2: a Node test must not use the browser fixtures"),
        "{found:?}"
    );
}

#[test]
fn a_node_test_beside_its_file_in_src_runs_and_imports_only_that_file() {
    let fixture = Fixture::new("web-specs-beside");
    good_tests(&fixture)
        .write(
            "web/src/core/mode.test.ts",
            "import assert from \"node:assert/strict\";\nimport { test } from \"node:test\";\nimport { a } from \"./mode.ts\";\n",
        )
        .write("web/src/services/x.ts", "export const x = 1;\n")
        .write(
            "web/src/services/x.test.ts",
            "import { x } from \"./x.ts\";\nimport { a } from \"../core/mode.ts\";\nimport { y } from \"esbuild\";\nimport type { Page } from \"@playwright/test\";\nimport { test } from \"../../tests/harness/fixtures.ts\";\nimport \"./y.ts\";\n",
        )
        .write("web/src/services/y.ts", "export const y = 1;\n")
        .write(
            "web/src/core/uses.ts",
            "import \"./mode.test.ts\";\nexport const u = 1;\n",
        )
        .write(
            "web/tests/m.test.ts",
            "import { test } from \"node:test\";\nimport \"../src/core/mode.test.ts\";\n",
        );
    let found = run(&fixture);
    let expected = [
        "web/src/core/uses.ts:1: imports \"./mode.test.ts\", a test file",
        "web/src/services/x.test.ts:2: imports \"../core/mode.ts\"; a test in web/src",
        "web/src/services/x.test.ts:3: imports \"esbuild\"; a test in web/src",
        "web/src/services/x.test.ts:4: imports \"@playwright/test\"; only web/tests/harness/fixtures.ts",
        "web/src/services/x.test.ts:5: a Node test must not use the browser fixtures",
        "web/src/services/x.test.ts:6: imports \"./y.ts\"; a test in web/src",
        "web/tests/m.test.ts:2: imports \"../src/core/mode.test.ts\", a test file",
    ];
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (problem, start) in found.iter().zip(expected) {
        assert!(problem.starts_with(start), "{found:?}");
    }
}

#[test]
fn a_node_test_in_src_without_its_file_beside_it_is_not_run() {
    let fixture = Fixture::new("web-specs-lonely");
    good_tests(&fixture)
        .write(
            "web/src/core/lonely.test.ts",
            "import { test } from \"node:test\";\n",
        )
        .write(
            "web/src/core/mode.spec.ts",
            "import { test } from \"../../tests/harness/fixtures.ts\";\n",
        );
    let found = run(&fixture);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(
        found[0].starts_with("web/src/core/lonely.test.ts is a test file no runner runs"),
        "{found:?}"
    );
    assert!(
        found[1].starts_with("web/src/core/mode.spec.ts is a test file no runner runs"),
        "{found:?}"
    );
}

#[test]
fn only_a_node_test_may_import_the_test_only_document() {
    let fixture = Fixture::new("web-specs-test-dom");
    good_tests(&fixture)
        .write("web/src/core/card.ts", "export const c = 1;\n")
        .write(
            "web/src/core/card.test.ts",
            "import { test } from \"node:test\";\nimport { JSDOM } from \"jsdom\";\nimport { c } from \"./card.ts\";\n",
        )
        .write(
            "web/tests/n.test.ts",
            "import { test } from \"node:test\";\nimport { JSDOM } from \"jsdom\";\nimport \"jsdom/lib/x.js\";\n",
        )
        .write("web/src/core/mode.ts", "import { JSDOM } from \"jsdom\";\n")
        .write(
            "web/tests/o.spec.ts",
            "import { test } from \"./harness/fixtures.ts\";\nimport { JSDOM } from \"jsdom\";\n",
        );
    let found = run(&fixture);
    let expected = [
        "web/src/core/mode.ts:1: imports \"jsdom\"; only a Node test",
        "web/tests/n.test.ts:3: imports \"jsdom/lib/x.js\"; only a Node test",
        "web/tests/o.spec.ts:2: imports \"jsdom\"; only a Node test",
    ];
    assert_eq!(found.len(), expected.len(), "{found:?}");
    for (problem, start) in found.iter().zip(expected) {
        assert!(problem.starts_with(start), "{found:?}");
    }
}
