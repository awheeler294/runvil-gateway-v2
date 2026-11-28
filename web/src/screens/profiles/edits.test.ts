// The changes the Profiles screen makes to the `profile` list (edits.ts;
// S-20.22, S-2.5, decision 538): the name checks in the sketch's words, a
// profile keeping its model order with new ticks last, models the tick list
// does not show kept where they are, an entry's other keys kept, and the
// last profile removed leaving the list out. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { nameProblem, profileChange, ticked } from "./edits.ts";

test("s20_22_s2_5_a_name_is_checked_as_the_gateway_checks_it", () => {
  const taken = ["default", "coding"];
  assert.equal(nameProblem("writing", taken), null);
  assert.equal(nameProblem("my evening", taken), null, "spaces inside are fine");
  assert.equal(nameProblem("", taken), "Give the profile a name.");
  assert.equal(nameProblem(" writing", taken), "The name can't start or end with a space.");
  assert.equal(nameProblem("writing ", taken), "The name can't start or end with a space.");
  assert.equal(nameProblem(".", taken), 'The name can\'t be "." or "..".');
  assert.equal(nameProblem("..", taken), 'The name can\'t be "." or "..".');
  assert.equal(nameProblem("my/profile", taken), "The name can't hold / or \\.");
  assert.equal(nameProblem("my\\profile", taken), "The name can't hold / or \\.");
  assert.equal(nameProblem("coding", taken), 'There is already a profile called "coding".');
  assert.equal(nameProblem("Coding", taken), null, "names are matched exactly (S-2.5)");
});

test("s20_22_d538_a_profile_keeps_its_order_and_new_ticks_go_last", () => {
  assert.deepEqual(ticked(["b", "a"], "c", true), ["b", "a", "c"]);
  assert.deepEqual(ticked(["b", "a", "c"], "a", false), ["b", "c"]);
  assert.deepEqual(ticked(["b", "c"], "a", true), ["b", "c", "a"], "ticked again: last");
  assert.deepEqual(ticked(["b"], "b", true), ["b"], "already ticked: no change");
  assert.deepEqual(ticked(["b"], "z", false), ["b"], "not ticked: no change");
});

test("s20_22_s20_21_a_new_profile_goes_at_the_end", () => {
  const made = profileChange({ kind: "add", name: "writing", models: ["qwen"] });
  assert.deepEqual(made.change([{ name: "default", models: [] }]), [
    { name: "default", models: [] },
    { name: "writing", models: ["qwen"] },
  ]);
  assert.deepEqual(made.change(undefined), [{ name: "writing", models: ["qwen"] }], "the first profile");
  assert.equal(made.missing(), false);
});

test("s20_22_d538_an_edit_keeps_other_keys_and_models_not_in_the_tick_list", () => {
  const current = [
    { name: "default", models: ["qwen", "whisper-small", "gemma"], note: "kept" },
    { name: "coding", models: ["coder"] },
  ];
  // The panel unticked gemma and ticked coder; whisper-small (a speech model) was never shown.
  const made = profileChange({ kind: "change", from: "default", name: "everyday", models: ["qwen", "whisper-small", "coder"] });
  assert.deepEqual(made.change(current), [
    { name: "everyday", models: ["qwen", "whisper-small", "coder"], note: "kept" },
    { name: "coding", models: ["coder"] },
  ]);
  assert.equal(made.missing(), false);
  const same = profileChange({ kind: "change", from: "coding", name: "coding", models: ["coder"] });
  assert.equal(same.change(current), undefined, "nothing changed: nothing is sent");
  assert.equal(same.missing(), false);
  const gone = profileChange({ kind: "change", from: "light", name: "light", models: [] });
  assert.equal(gone.change(current), undefined);
  assert.equal(gone.missing(), true, "the profile is not there any more");
});

test("s20_22_d538_remove_takes_the_profile_out_and_the_last_one_leaves_the_list_out", () => {
  const current = [
    { name: "default", models: [] },
    { name: "coding", models: [] },
  ];
  const made = profileChange({ kind: "remove", name: "default" });
  assert.deepEqual(made.change(current), [{ name: "coding", models: [] }]);
  const last = profileChange({ kind: "remove", name: "coding" });
  assert.equal(last.change([{ name: "coding", models: [] }]), null, "null leaves the key out (S-2.7)");
  const gone = profileChange({ kind: "remove", name: "light" });
  assert.equal(gone.change(current), undefined);
  assert.equal(gone.missing(), true);
});
