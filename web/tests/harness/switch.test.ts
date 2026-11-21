// Checks of the browser tests' on switch (switch.ts), run by Node's own test
// runner without starting Chrome: `npm run test:unit`.

import assert from "node:assert/strict";
import { existsSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { pid } from "node:process";
import { test } from "node:test";

import {
  NETWORK_ENV,
  REAL_HF_ARG,
  REAL_HF_ENV,
  REAL_HF_SPEC,
  SWITCH_ARG,
  SWITCH_ENV,
  checkSwitch,
  childRun,
  ignoredSpecs,
  processAlive,
  readMark,
  realHfOn,
  refusedModes,
  removeMark,
  switchedOn,
  writeMark,
} from "./switch.ts";

const TOKEN = "one-run-token";
const mark = { token: TOKEN, pid: 4242 };
const alive = (): boolean => true;
const gone = (): boolean => false;

test("the switch lives only in the child's environment, and only from the one-run argument", () => {
  const parent = { PATH: "x", [SWITCH_ENV]: "owner-approved", [REAL_HF_ENV]: "old", [NETWORK_ENV]: "1" };
  const off = childRun(["--grep", "a"], parent, TOKEN);
  assert.deepEqual(off.args, ["--grep", "a"]);
  assert.equal(off.env[SWITCH_ENV], undefined, "a switch left in the window does not count");
  assert.equal(off.env[REAL_HF_ENV], undefined);
  assert.equal(off.env[NETWORK_ENV], undefined, "a network switch left in the window does not count");
  assert.equal(off.env["PATH"], "x");
  assert.equal(parent[SWITCH_ENV], "owner-approved", "the parent's environment is not changed");

  const on = childRun([SWITCH_ARG, "--grep", "a"], { PATH: "x", [NETWORK_ENV]: "1" }, TOKEN);
  assert.deepEqual(on.args, ["--grep", "a"]);
  assert.equal(on.env[SWITCH_ENV], TOKEN, "this run's own token");
  assert.equal(on.env[REAL_HF_ENV], undefined, "the real Hugging Face test only with its own argument");
  assert.equal(on.env[NETWORK_ENV], undefined);
  assert.deepEqual(on.refused, []);

  const real = childRun([SWITCH_ARG, REAL_HF_ARG], {}, TOKEN);
  assert.deepEqual(real.args, []);
  assert.equal(real.env[SWITCH_ENV], TOKEN);
  assert.equal(real.env[REAL_HF_ENV], TOKEN);
  assert.equal(real.env[NETWORK_ENV], "1", "for browser-gateway --real-hf, in this run only");

  const alone = childRun([REAL_HF_ARG], {}, TOKEN);
  assert.equal(alone.env[REAL_HF_ENV], undefined, "never without the owner's switch");
  assert.equal(alone.env[NETWORK_ENV], undefined);
});

test("modes that open a browser or inspector outside the guard are refused", () => {
  for (const arg of ["--ui", "--ui-port=0", "--ui-host", "--debug", "--headed", "-u"]) {
    assert.notDeepEqual(refusedModes(["node", "cli.js", "test", arg], {}), [], arg);
  }
  // More than one worker would share the run's one Chrome context.
  for (const arg of ["--workers", "--workers=2", "-j", "-j2", "-j=2"]) {
    assert.notDeepEqual(refusedModes(["node", "cli.js", "test", arg], {}), [], arg);
  }
  assert.notDeepEqual(refusedModes([], { PWDEBUG: "1" }), []);
  assert.notDeepEqual(refusedModes([], { PWDEBUG: "" }), [], "set at all");
  assert.deepEqual(refusedModes(["node", "cli.js", "test", "--grep", "x", "--list"], { PATH: "x" }), []);
  assert.notDeepEqual(childRun([SWITCH_ARG, "--headed"], {}, TOKEN).refused, []);
  assert.notDeepEqual(childRun([SWITCH_ARG], { PWDEBUG: "console" }, TOKEN).refused, []);
});

test("the config refuses unless this run's token is set by a test.ts that still runs", () => {
  const on = { [SWITCH_ENV]: TOKEN };
  assert.throws(() => checkSwitch(["test"], {}, mark, alive), /switched off/);
  assert.throws(() => checkSwitch(["test"], { [SWITCH_ENV]: "owner-approved" }, mark, alive), /switched off/);
  assert.throws(() => checkSwitch(["test"], { [SWITCH_ENV]: "" }, { token: "", pid: 1 }, alive), /switched off/);
  // `npx playwright test` with the switch left in the window: no mark, an
  // old mark, or a mark whose test.ts has ended.
  assert.throws(() => checkSwitch(["test"], on, undefined, alive), /switched off/);
  assert.throws(() => checkSwitch(["test"], on, { token: "another-run", pid: 4242 }, alive), /switched off/);
  assert.throws(() => checkSwitch(["test"], on, mark, gone), /switched off/);
  assert.doesNotThrow(() => checkSwitch(["test"], on, mark, alive));
  assert.equal(switchedOn(on, mark, alive), true);
  assert.equal(switchedOn(on, mark, gone), false);
  assert.throws(() => checkSwitch(["test", "--ui"], on, mark, alive), /--ui/);
  assert.throws(() => checkSwitch(["test"], { ...on, PWDEBUG: "1" }, mark, alive), /PWDEBUG/);
});

test("the mark is written for one run, read back, and removed", () => {
  const dir = mkdtempSync(join(tmpdir(), "rgw-switch-"));
  try {
    const file = join(dir, "cache", "run.json");
    assert.equal(readMark(file), undefined, "no mark");
    writeMark({ token: TOKEN, pid }, file);
    assert.deepEqual(readMark(file), { token: TOKEN, pid });
    removeMark(file);
    assert.equal(existsSync(file), false);
    removeMark(file);
    for (const bad of ["", "{", "[]", '{"token": 3, "pid": 1}', '{"token": "a"}', '{"token": "", "pid": 1}']) {
      writeFileSync(file, bad);
      assert.equal(readMark(file), undefined, bad);
    }
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
  assert.equal(processAlive(pid), true, "this process runs");
});

test("the real Hugging Face test runs only with its one-run argument, and then alone", () => {
  const spec = (name: string) => ["C:", "x", "web", "tests", name].join("\\");
  const on = { [SWITCH_ENV]: TOKEN, [REAL_HF_ENV]: TOKEN };
  assert.equal(realHfOn(on, mark, alive), true);
  assert.equal(realHfOn({ [SWITCH_ENV]: TOKEN }, mark, alive), false);
  assert.equal(realHfOn({ [SWITCH_ENV]: TOKEN, [NETWORK_ENV]: "1" }, mark, alive), false, "a leftover network switch");
  assert.equal(realHfOn({ ...on, [REAL_HF_ENV]: "old" }, mark, alive), false);
  assert.equal(realHfOn(on, mark, gone), false);
  assert.equal(realHfOn(on, undefined, alive), false);
  const off = ignoredSpecs(false);
  assert.equal(off.test(spec(REAL_HF_SPEC)), true, "left out of every normal run");
  assert.equal(off.test(`/x/web/tests/${REAL_HF_SPEC}`), true);
  assert.equal(off.test(spec("discover.spec.ts")), false);
  assert.equal(off.test(spec("not-real-hf.spec.ts")), false);
  const alone = ignoredSpecs(true);
  assert.equal(alone.test(spec(REAL_HF_SPEC)), false, "the only test run");
  assert.equal(alone.test(spec("discover.spec.ts")), true);
  assert.equal(alone.test(spec("not-real-hf.spec.ts")), true);
});
