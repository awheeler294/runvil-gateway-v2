// Whether the Gateway has been stopped from this page (gateway-stopped.ts,
// S-20.28): the Settings screen watches it to take its side list away.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { markStopped, stopped } from "./gateway-stopped.ts";

test("s20_28_the_page_knows_once_the_gateway_was_stopped_from_it", () => {
  const heard: boolean[] = [];
  const stop = stopped.watch((now) => heard.push(now));
  assert.deepEqual(heard, [false]);
  markStopped();
  markStopped();
  assert.deepEqual(heard, [false, true], "told once");
  assert.equal(stopped.now(), true);
  stop();
});
