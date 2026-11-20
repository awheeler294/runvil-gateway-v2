// Runs the browser tests (R-72): `node test.ts [playwright test options]`,
// or `npm test`. They are switched off (KNOWN-PROBLEMS.md, 2026-11-19): only
// the owner switches them on, for one run, with `node test.ts
// --owner-approved …` (and `--real-hf` for the one test against the real
// Hugging Face). This run gets a new random token: it is written with this
// process's number into the mark file and given to Playwright's own process
// only, and the mark is removed when Playwright ends, so nothing stays on in
// the window and a switch left in a window never counts
// (tests/harness/switch.ts). It runs Playwright's own command line with two
// more settings for Playwright itself (never for the Gateway, which the
// tests start with an environment of its own): no browser download, ever
// (the tests use the installed Google Chrome), and Playwright's
// compiled-test cache inside node_modules instead of the computer's
// temporary folder.

import { spawnSync } from "node:child_process";
import { randomUUID } from "node:crypto";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { argv, execPath, exit, pid } from "node:process";

import { SWITCH_ENV, childRun, removeMark, writeMark } from "./tests/harness/switch.ts";

const web = dirname(fileURLToPath(import.meta.url));
const cli = join(web, "node_modules", "@playwright", "test", "cli.js");
const token = randomUUID();
const child = childRun(argv.slice(2), process.env, token);
if (child.refused.length > 0) {
  console.error(
    `refused: ${child.refused.join(", ")} can open Playwright's own browser or inspector outside the guarded fixtures`,
  );
  exit(1);
}
const switched = child.env[SWITCH_ENV] !== undefined;
if (switched) {
  writeMark({ token, pid });
}
// Ctrl+C reaches Playwright too; this process waits for it to end, then
// removes the mark.
process.on("SIGINT", () => {});
let status = 1;
try {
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
  status = run.status ?? 1;
} finally {
  if (switched) {
    removeMark();
  }
}
exit(status);
