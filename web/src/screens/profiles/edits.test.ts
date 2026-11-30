// The changes the Profiles screen makes to the `profile` list (edits.ts;
// S-20.22, S-2.5, decision 538): the name checks in the sketch's words, a
// profile keeping its model order with new ticks last, models the tick list
// does not show kept where they are, an entry's other keys kept, and the
// last profile removed leaving the list out. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { nameProblem, profileChange, ticked, tickedSpeech } from "./edits.ts";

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

const SPEECH = [
  { name: "base", role: "interim", source: "b" },
  { name: "tiny", role: "interim", source: "t" },
  { name: "small", role: "final", source: "s" },
  { name: "medium", role: "final", source: "m" },
] as const;

test("s20_22_s23_3_a_fast_speech_model_alone_is_fine_and_an_accurate_one_joins_it", () => {
  assert.deepEqual(tickedSpeech(["qwen"], SPEECH, "base", true), { models: ["qwen", "base"], hint: null });
  assert.deepEqual(tickedSpeech(["qwen", "base"], SPEECH, "small", true), { models: ["qwen", "base", "small"], hint: null });
  // Unticking the accurate one, then the fast one: both go.
  assert.deepEqual(tickedSpeech(["qwen", "base", "small"], SPEECH, "small", false), { models: ["qwen", "base"], hint: null });
  assert.deepEqual(tickedSpeech(["qwen", "base"], SPEECH, "base", false), { models: ["qwen"], hint: null });
});

test("s20_22_s23_3_an_accurate_speech_model_with_no_fast_one_ticks_nothing_and_says_why", () => {
  // The owner's decision 626: nothing is ticked for the owner.
  assert.deepEqual(tickedSpeech(["qwen"], SPEECH, "small", true), {
    models: ["qwen"],
    hint: {
      kind: "stop",
      text: "Tick a fast speech model first. small is an accurate one: it only corrects what a fast one has typed, so a profile can't have it on its own.",
      first: null,
    },
  });
});

test("s20_22_s23_3_a_second_fast_or_accurate_speech_model_takes_the_other_one_s_place", () => {
  // The owner's decision 626: in the other one's place, with a line saying so.
  assert.deepEqual(tickedSpeech(["base", "qwen", "small"], SPEECH, "tiny", true), {
    models: ["tiny", "qwen", "small"],
    hint: { kind: "info", text: "A profile has only one fast speech model, so tiny takes the place of base.", first: null },
  });
  assert.deepEqual(tickedSpeech(["base", "small"], SPEECH, "medium", true), {
    models: ["base", "medium"],
    hint: { kind: "info", text: "A profile has only one accurate speech model, so medium takes the place of small.", first: null },
  });
});

/**
 * The old bug https://github.com/cppalliance/runvil-gateway/issues/29:
 * removing one speech model failed with a raw error and no hint which one
 * could go first. Unticking the fast one while an accurate one is ticked
 * is not taken, and the hint names the one to untick first.
 */
test("s20_22_s23_3_unticking_the_fast_one_while_an_accurate_one_is_ticked_names_the_one_to_untick_first", () => {
  assert.deepEqual(tickedSpeech(["qwen", "base", "small"], SPEECH, "base", false), {
    models: ["qwen", "base", "small"],
    hint: {
      kind: "stop",
      text: "Untick small first. It is the accurate one, and a profile can't have an accurate speech model without a fast one. To change the fast one instead, just tick the other fast one.",
      first: "small",
    },
  });
  // With no other fast one, no word about ticking it.
  assert.deepEqual(tickedSpeech(["base", "small"], [SPEECH[0], SPEECH[2]], "base", false).hint?.text, "Untick small first. It is the accurate one, and a profile can't have an accurate speech model without a fast one.");
});
