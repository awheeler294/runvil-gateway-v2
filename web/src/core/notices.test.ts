// The notices (notices.ts): a watcher can be stopped, and the same notice
// is not shown twice (S-20.6). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Shown, clearLoadFailures, clearNotices, clearRestart, dismiss, notify, setRestart, watch } from "./notices.ts";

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

test("s20_21_the_restart_notice_stays_and_cannot_be_closed", () => {
  const heard: Shown[] = [];
  const stop = watch((now) => heard.push(now));
  assert.equal(heard[0]?.restart, null, "none at first");
  setRestart("Restart the Gateway for these changes: Quit it from the tray and start it again.");
  setRestart("Restart the Gateway for these changes: Quit it from the tray and start it again.");
  assert.equal(heard.length, 2, "told once");
  assert.equal(heard[1]?.restart, "Restart the Gateway for these changes: Quit it from the tray and start it again.");
  assert.deepEqual(heard[1]?.notices, heard[0]?.notices, "it is not one of the notices that close");
  stop();
});

test("s20_6_the_notices_are_cleared_but_not_the_restart_notice_or_banner", () => {
  const heard: Shown[] = [];
  const stop = watch((now) => heard.push(now));
  notify("error", "an old refusal");
  setRestart("Restart the Gateway for these changes: Quit it from the tray and start it again.");
  clearNotices();
  const now = heard.at(-1);
  assert.deepEqual(now?.notices, []);
  assert.equal(now?.restart, "Restart the Gateway for these changes: Quit it from the tray and start it again.");
  stop();
});

test("s20_36_a_notice_can_carry_a_link_to_a_log_or_words_in_its_place", () => {
  const heard: Shown[] = [];
  const stop = watch((now) => heard.push(now));
  let opened = 0;
  const open = (): void => {
    opened += 1;
  };
  notify("error", "gemma could not load.", { link: { label: "Open its log", open } });
  notify("error", "gemma could not load.");
  const shown = heard.at(-1)?.notices;
  assert.equal(shown?.length, 1, "the same words are shown once, with the link");
  assert.equal(shown?.[0]?.link?.label, "Open its log");
  shown?.[0]?.link?.open();
  assert.equal(opened, 1);
  notify("error", "in the panel", { aside: "To see its whole log, open Settings in a browser from the tray." });
  assert.equal(heard.at(-1)?.notices.at(-1)?.aside, "To see its whole log, open Settings in a browser from the tray.");
  clearNotices();
  stop();
});

test("s20_21_s20_22_the_restart_notice_goes_when_a_switch_back_needs_no_restart", () => {
  const heard: Shown[] = [];
  const stop = watch((now) => heard.push(now));
  setRestart("Restart the Gateway to start profile coding.");
  assert.equal(heard.at(-1)?.restart, "Restart the Gateway to start profile coding.");
  clearRestart();
  assert.equal(heard.at(-1)?.restart, null);
  const told = heard.length;
  clearRestart();
  assert.equal(heard.length, told, "nothing to clear: nobody is told");
  stop();
});

test("s20_6_a_models_load_failure_notice_goes_by_its_name_and_no_other_notice_does", () => {
  const heard: Shown[] = [];
  const stop = watch((now) => heard.push(now));
  notify("error", "m ran out of memory", { model: "m" });
  notify("error", "n ran out of memory", { model: "n" });
  notify("error", "another refusal");
  notify("success", "m: a green one");
  clearLoadFailures("m");
  assert.deepEqual(heard.at(-1)?.notices.map((notice) => notice.text), ["n ran out of memory", "another refusal", "m: a green one"]);
  clearNotices();
  stop();
});
