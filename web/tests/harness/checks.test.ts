// Checks of the small rules the fixtures and the harness's own browser tests
// use (checks.ts), run by Node's own test runner without starting Chrome:
// `npm run test:unit`.

import assert from "node:assert/strict";
import { test } from "node:test";

import { HEADLESS_CHROME, foreignProblem } from "./checks.ts";

/** The user agent of the installed Chrome 157, started headless by Playwright. */
const HEADLESS_157 =
  "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) HeadlessChrome/157.0.8103.79 Safari/537.36";

test("headless Chrome's user agent says HeadlessChrome, which the old check missed", () => {
  assert.match(HEADLESS_157, HEADLESS_CHROME);
  assert.doesNotMatch(HEADLESS_157, / Chrome\/\d+\./, "the old pattern did not match headless Chrome");
  assert.doesNotMatch(HEADLESS_157.replace("HeadlessChrome", "Chrome"), HEADLESS_CHROME, "a Chrome with a window");
  assert.doesNotMatch(HEADLESS_157.replace("HeadlessChrome", "HeadlessChromium"), HEADLESS_CHROME);
});

test("the network guard passes no foreign request and fails any", () => {
  assert.equal(foreignProblem([]), undefined);
  const problem = foreignProblem(["http://192.0.2.1/outside"]) ?? "";
  assert.match(problem, /requests to hosts other than the Gateway and the stand-in/);
  assert.match(problem, /http:\/\/192\.0\.2\.1\/outside/);
});
