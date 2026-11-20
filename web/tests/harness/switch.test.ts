// Checks of the browser tests' on switch (switch.ts), run by Node's own test
// runner without starting Chrome: `npm run test:unit`.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  NETWORK_ENV,
  REAL_HF_SPEC,
  SWITCH_ARG,
  SWITCH_ENV,
  checkSwitch,
  childRun,
  ignoredSpecs,
  realHfOn,
  refusedModes,
} from "./switch.ts";

test("the switch lives only in the child's environment, and only from the one-run argument", () => {
  const parent = { PATH: "x", [SWITCH_ENV]: "owner-approved" };
  const off = childRun(["--grep", "a"], parent);
  assert.deepEqual(off.args, ["--grep", "a"]);
  assert.equal(off.env[SWITCH_ENV], undefined, "a switch left in the window does not count");
  assert.equal(off.env["PATH"], "x");
  assert.equal(parent[SWITCH_ENV], "owner-approved", "the parent's environment is not changed");

  const on = childRun([SWITCH_ARG, "--grep", "a"], { PATH: "x" });
  assert.deepEqual(on.args, ["--grep", "a"]);
  assert.equal(on.env[SWITCH_ENV], "owner-approved");
  assert.deepEqual(on.refused, []);
});

test("modes that open a browser or inspector outside the guard are refused", () => {
  for (const arg of ["--ui", "--ui-port=0", "--ui-host", "--debug", "--headed", "-u"]) {
    assert.notDeepEqual(refusedModes(["node", "cli.js", "test", arg], {}), [], arg);
  }
  assert.notDeepEqual(refusedModes([], { PWDEBUG: "1" }), []);
  assert.notDeepEqual(refusedModes([], { PWDEBUG: "" }), [], "set at all");
  assert.deepEqual(refusedModes(["node", "cli.js", "test", "--grep", "x", "--list"], { PATH: "x" }), []);
  assert.notDeepEqual(childRun([SWITCH_ARG, "--headed"], {}).refused, []);
  assert.notDeepEqual(childRun([SWITCH_ARG], { PWDEBUG: "console" }).refused, []);
});

test("the config refuses unless switched on, and refuses the browser's own modes even then", () => {
  assert.throws(() => checkSwitch(["test"], {}), /switched off/);
  assert.throws(() => checkSwitch(["test"], { [SWITCH_ENV]: "yes" }), /switched off/);
  assert.doesNotThrow(() => checkSwitch(["test"], { [SWITCH_ENV]: "owner-approved" }));
  assert.throws(() => checkSwitch(["test", "--ui"], { [SWITCH_ENV]: "owner-approved" }), /--ui/);
  assert.throws(() => checkSwitch(["test"], { [SWITCH_ENV]: "owner-approved", PWDEBUG: "1" }), /PWDEBUG/);
});

test("the real Hugging Face test runs only with the network switch, and then alone", () => {
  const spec = (name: string) => ["C:", "x", "web", "tests", name].join("\\");
  const off = ignoredSpecs({});
  assert.equal(realHfOn({}), false);
  assert.equal(realHfOn({ [NETWORK_ENV]: "yes" }), false);
  assert.equal(off.test(spec(REAL_HF_SPEC)), true, "left out of every normal run");
  assert.equal(off.test(`/x/web/tests/${REAL_HF_SPEC}`), true);
  assert.equal(off.test(spec("discover.spec.ts")), false);
  assert.equal(off.test(spec("not-real-hf.spec.ts")), false);
  const on = ignoredSpecs({ [NETWORK_ENV]: "1" });
  assert.equal(realHfOn({ [NETWORK_ENV]: "1" }), true);
  assert.equal(on.test(spec(REAL_HF_SPEC)), false, "the only test run");
  assert.equal(on.test(spec("discover.spec.ts")), true);
  assert.equal(on.test(spec("not-real-hf.spec.ts")), true);
});
