// The notices (notices.ts): a watcher can be stopped, and the same notice
// is not shown twice (S-20.6). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Shown, dismiss, notify, watch } from "./notices.ts";

test("s20_6_a_notices_watcher_hears_changes_until_its_stop", () => {
  const heard: Shown[] = [];
  const stop = watch((now) => heard.push(now));
  assert.equal(heard.length, 1, "told at once");
  notify("success", "Unloaded a to make room.");
  notify("success", "Unloaded a to make room.");
  assert.equal(heard.length, 2, "the same notice is shown once");
  const shown = heard[1]?.notices[0];
  assert.deepEqual(shown, { kind: "success", text: "Unloaded a to make room." });
  stop();
  if (shown !== undefined) {
    dismiss(shown);
  }
  notify("error", "later");
  assert.equal(heard.length, 2, "nothing is heard after the stop");
});
