// Runs the browser tests (R-72): `node test.ts [playwright test options]`,
// or `npm test`. They are switched off (KNOWN-PROBLEMS.md, 2026-11-19): only
// the owner switches them on, for one run, with `node test.ts
// --owner-approved …`, which sets the switch in Playwright's own process and
// nowhere else, so nothing stays on in the window (tests/harness/switch.ts).
// A switch left in the window's environment never counts. It runs
// Playwright's own command line with two more settings for Playwright itself
// (never for the Gateway, which the tests start with an environment of its
// own): no browser download, ever (the tests use the installed Google
// Chrome), and Playwright's compiled-test cache inside node_modules instead
// of the computer's temporary folder.

import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { argv, execPath, exit } from "node:process";

import { childRun } from "./tests/harness/switch.ts";

const web = dirname(fileURLToPath(import.meta.url));
const cli = join(web, "node_modules", "@playwright", "test", "cli.js");
const child = childRun(argv.slice(2), process.env);
if (child.refused.length > 0) {
  console.error(
    `refused: ${child.refused.join(", ")} can open Playwright's own browser or inspector outside the guarded fixtures`,
  );
  exit(1);
}
const run = spawnSync(execPath, [cli, "test", ...child.args], {
  cwd: web,
  stdio: "inherit",
  env: {
    ...child.env,
    PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD: "1",
    PLAYWRIGHT_TRANSFORM_CACHE_DIR: join(web, "node_modules", ".cache", "playwright-transform"),
  },
});
if (run.error !== undefined) {
  console.error(`cannot run Playwright: ${run.error.message}`);
}
exit(run.status ?? 1);
