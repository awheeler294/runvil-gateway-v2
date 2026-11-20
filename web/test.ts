// Runs the browser tests (R-72): `node test.ts [playwright test options]`,
// or `npm test`. It runs Playwright's own command line with two settings
// for Playwright itself (never for the Gateway, which the tests start with
// an environment of its own): no browser download, ever (the tests use the
// installed Google Chrome), and Playwright's compiled-test cache inside
// node_modules instead of the computer's temporary folder.

import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";
import { argv, execPath, exit } from "node:process";

const web = dirname(fileURLToPath(import.meta.url));
const cli = join(web, "node_modules", "@playwright", "test", "cli.js");
const run = spawnSync(execPath, [cli, "test", ...argv.slice(2)], {
  cwd: web,
  stdio: "inherit",
  env: {
    ...process.env,
    PLAYWRIGHT_SKIP_BROWSER_DOWNLOAD: "1",
    PLAYWRIGHT_TRANSFORM_CACHE_DIR: join(web, "node_modules", ".cache", "playwright-transform"),
  },
});
if (run.error !== undefined) {
  console.error(`cannot run Playwright: ${run.error.message}`);
}
exit(run.status ?? 1);
