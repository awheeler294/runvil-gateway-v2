// What the Profiles screen shows (view.ts; S-20.22, decision 538, the
// approved sketch sketches/profiles.html), as plain values: "Active" and
// "Starts next time", Activate shown, hidden or greyed, the staged changes
// drawn on the cards, each model by name with no count, the New / Edit
// panel with its warnings and Remove's question, and the warning when the
// saved selection names no profile. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { APPLY_FIRST, type ProfilesState, READING, NEXT_START_LIST, NO_MODELS, cards, danglingWarning, editView } from "./view.ts";

const LIVE: ProfilesState = {
  known: true,
  inEffect: [
    { name: "default", models: ["qwen8", "qwen4"] },
    { name: "coding", models: ["coder"] },
    { name: "light", models: [] },
  ],
  staged: null,
  localModels: [
    { name: "qwen4", source: "Qwen/Qwen3-4B-GGUF:Q4_K_M" },
    { name: "qwen8", source: "Qwen/Qwen3-8B-GGUF:Q4_K_M" },
    { name: "coder", source: "acme/Coder-GGUF:Q4_K_M" },
  ],
  running: "default",
  saved: "default",
};

test("s20_22_c7_2_active_on_the_running_profile_and_activate_on_the_others", () => {
  const shown = cards(LIVE);
  assert.deepEqual(
    shown.map((card) => [card.name, card.active, card.next, card.activate]),
    [
      ["default", true, false, null],
      ["coding", false, false, "on"],
      ["light", false, false, "on"],
    ],
  );
  assert.equal(shown[1]?.target, "coding");
  assert.ok(shown.every((card) => card.waiting === null && card.hint === null && card.edit));
});

/**
 * The old bug https://github.com/cppalliance/runvil-gateway/issues/28: the
 * status line said "0 models" while the profile had two. No count: each
 * card names its models.
 */
test("s20_22_each_card_names_its_models_with_no_count", () => {
  const shown = cards({ ...LIVE, inEffect: [...LIVE.inEffect, { name: "speech", models: ["whisper", "qwen4"] }] });
  assert.deepEqual(shown[0]?.models, [
    { name: "qwen8", local: true },
    { name: "qwen4", local: true },
  ]);
  assert.equal(shown[2]?.models.length, 0);
  assert.equal(shown[2]?.noModels, NO_MODELS);
  assert.equal(shown[0]?.noModels, null);
  // A model the tick list does not show (a speech model, feature 32) is named with no tag.
  assert.deepEqual(shown[3]?.models, [
    { name: "whisper", local: false },
    { name: "qwen4", local: true },
  ]);
  assert.ok(!JSON.stringify(shown).includes("0 models"));
});

test("s20_22_c7_3_starts_next_time_on_the_saved_selection_when_it_differs", () => {
  const shown = cards({ ...LIVE, saved: "coding" });
  assert.deepEqual(
    shown.map((card) => [card.name, card.active, card.next, card.activate]),
    [
      ["default", true, false, "on"],
      ["coding", false, true, null],
      ["light", false, false, "on"],
    ],
  );
  const none = cards({ ...LIVE, running: null, saved: null });
  assert.ok(none.every((card) => !card.active && !card.next && card.activate === "on"), "no profile running or saved");
});

/**
 * The old bug https://github.com/cppalliance/runvil-gateway/issues/30: "Set
 * Active" on a new, unapplied profile chose "No profile". Activate is
 * greyed on every profile waiting for Apply (decision 538).
 */
test("s20_22_d538_a_profile_waiting_for_apply_has_activate_greyed", () => {
  const staged = [
    { name: "default", models: ["qwen8", "qwen4", "coder"] },
    { name: "code", models: ["coder"] },
    { name: "light", models: [] },
    { name: "writing", models: ["qwen8"] },
  ];
  const shown = cards({ ...LIVE, staged });
  assert.deepEqual(
    shown.map((card) => [card.name, card.kind, card.was, card.waiting, card.activate, card.edit]),
    [
      ["default", "changed", null, "Changed, not applied yet", null, true],
      ["code", "renamed", "coding", "Renamed, not applied yet", "greyed", true],
      ["light", "live", null, null, "on", true],
      ["writing", "new", null, "New, not applied yet", "greyed", true],
    ],
  );
  assert.equal(shown[0]?.active, true, "the running profile, changed, is still Active");
  assert.equal(shown[0]?.hint, NEXT_START_LIST);
  assert.equal(shown[1]?.hint, APPLY_FIRST);
  assert.equal(shown[3]?.hint, APPLY_FIRST);
  assert.equal(shown[1]?.target, "coding");
  const changedOther = cards({ ...LIVE, staged: [LIVE.inEffect[0]!, { name: "coding", models: [] }, LIVE.inEffect[2]!] });
  assert.equal(changedOther[1]?.activate, "greyed");
  assert.equal(changedOther[1]?.hint, null);
  // A removal then an addition at the end is no rename; a removed card has no Edit.
  const moved = cards({ ...LIVE, staged: [LIVE.inEffect[0]!, LIVE.inEffect[2]!, { name: "new", models: [] }] });
  assert.deepEqual(
    moved.map((card) => [card.name, card.kind]),
    [
      ["default", "live"],
      ["light", "live"],
      ["new", "new"],
      ["coding", "removed"],
    ],
  );
  assert.equal(moved[3]?.edit, false);
  assert.equal(moved[3]?.activate, "greyed");
  assert.equal(moved[3]?.waiting, "Removed when you apply");
  // In the place of a removed profile but with other models: removed and new, not renamed.
  const replaced = cards({ ...LIVE, staged: [LIVE.inEffect[0]!, LIVE.inEffect[1]!, { name: "writing", models: ["qwen8"] }] });
  assert.deepEqual(
    replaced.map((card) => [card.name, card.kind]),
    [
      ["default", "live"],
      ["coding", "live"],
      ["writing", "new"],
      ["light", "removed"],
    ],
  );
});

test("s20_22_c12_2_the_saved_selection_naming_no_profile_is_warned", () => {
  assert.equal(danglingWarning(LIVE), null);
  assert.equal(danglingWarning({ ...LIVE, saved: null }), null);
  assert.equal(danglingWarning({ ...LIVE, known: false, saved: "gone" }), null);
  assert.equal(
    danglingWarning({ ...LIVE, saved: "gone" }),
    'The Gateway will start with no profile next time: there is no profile called "gone" any more. Activate one to choose.',
  );
});

test("s20_22_d538_the_panel_ticks_local_models_in_order_and_warns_for_the_starting_profile", () => {
  const fresh = editView(LIVE, { orig: null, live: null, name: "", models: [], error: null, asking: false });
  assert.equal(fresh.title, "New profile");
  assert.equal(fresh.canRemove, false);
  assert.deepEqual(
    fresh.ticks.map((tick) => [tick.name, tick.source, tick.order]),
    [
      ["qwen4", "Qwen/Qwen3-4B-GGUF:Q4_K_M", null],
      ["qwen8", "Qwen/Qwen3-8B-GGUF:Q4_K_M", null],
      ["coder", "acme/Coder-GGUF:Q4_K_M", null],
    ],
  );
  const editing = editView(LIVE, { orig: "default", live: "default", name: "default", models: ["qwen8", "whisper", "qwen4"], error: null, asking: false });
  assert.equal(editing.title, 'Edit "default"');
  assert.equal(editing.canRemove, true);
  assert.deepEqual(
    editing.ticks.map((tick) => tick.order),
    [2, 1, null],
    "numbered in the profile's order, counting only the models shown",
  );
  assert.equal(editing.warning, null, "not renamed");
  const renaming = editView(LIVE, { orig: "default", live: "default", name: "everyday", models: [], error: null, asking: false });
  assert.equal(
    renaming.warning,
    'This is the profile the Gateway starts with. After you apply the new name, the next start finds no profile called "default" and starts with no profile, unless you activate "everyday" after applying.',
  );
  const other = editView(LIVE, { orig: "coding", live: "coding", name: "code", models: [], error: null, asking: false });
  assert.equal(other.warning, null, "only the profile the Gateway starts with warns");
  const asking = editView(LIVE, { orig: "default", live: "default", name: "default", models: [], error: null, asking: true });
  assert.equal(asking.question, 'Remove the profile "default"? It waits in the orange bar until you apply.');
  assert.equal(asking.questionWarning, "It is the profile the Gateway starts with: after you apply, the next start loads no profile unless you activate another one.");
  const askingOther = editView(LIVE, { orig: "light", live: "light", name: "light", models: [], error: null, asking: true });
  assert.equal(askingOther.questionWarning, null);
  assert.equal(editView(LIVE, { orig: "default", live: "default", name: "default", models: [], error: null, asking: false }).question, null);
});

test("s20_22_the_panel_says_it_is_still_reading_until_the_models_are_read", () => {
  const draft = { orig: null, live: null, name: "", models: [], error: null, asking: false };
  assert.equal(editView(LIVE, draft).reading, false);
  assert.equal(editView({ ...LIVE, known: false, localModels: [] }, draft).reading, true);
  assert.equal(READING, "Still reading the models…");
});
