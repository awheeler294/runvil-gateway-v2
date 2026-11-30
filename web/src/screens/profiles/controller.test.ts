// The Profiles screen's controller (controller.ts; S-20.22, S-20.21,
// S-20.6, C-7.3, decision 538) on a fake store: New and Edit open the
// panel, Save checks the name and stages the `profile` list, a refusal
// shows its problems, a 412 keeps what was typed, Remove asks first,
// Activate sends the switch and sets or clears the restart notice, the
// saved selection naming no profile is said once, one change at a time,
// and every watch stopped when the screen closes. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type ProfileEdit, type ProfilesState, type ProfilesView, type SettingsOutcome, STALE_WORDS, openProfiles, restartAfterSwitch } from "./controller.ts";

const LIVE: ProfilesState = {
  known: true,
  inEffect: [
    { name: "default", models: ["qwen8", "whisper"] },
    { name: "coding", models: ["coder"] },
  ],
  staged: null,
  localModels: [
    { name: "qwen4", source: "q4" },
    { name: "qwen8", source: "q8" },
    { name: "coder", source: "c" },
  ],
  speechModels: [],
  running: "default",
  saved: "default",
};

function fixture(first: ProfilesState = LIVE, broken = false) {
  let value = first;
  const watchers = new Set<(now: ProfilesState) => void>();
  const staged: ProfileEdit[] = [];
  const outcomes: { outcome: SettingsOutcome; missing: boolean }[] = [];
  const switched: string[] = [];
  const restarts: (string | null)[] = [];
  const notices: string[] = [];
  const views: ProfilesView[] = [];
  let refreshed = 0;
  let gate: Promise<void> | undefined;
  let open: (() => void) | undefined;
  const screen = openProfiles(
    {
      profiles: {
        now: () => value,
        watch(watcher) {
          watchers.add(watcher);
          watcher(value);
          return () => {
            watchers.delete(watcher);
          };
        },
      },
      refresh() {
        refreshed += 1;
        return Promise.resolve();
      },
      async stage(edit) {
        staged.push(edit);
        if (broken) {
          throw new Error("lost");
        }
        if (gate !== undefined) {
          await gate;
        }
        return outcomes.shift() ?? { outcome: { kind: "staged" }, missing: false };
      },
      switchTo(name) {
        switched.push(name);
        if (broken) {
          return Promise.reject(new Error("lost"));
        }
        return Promise.resolve(name === "coding" ? { kind: "switched", restartRequired: true } : name === "default" ? { kind: "switched", restartRequired: false } : { kind: "failed" });
      },
      applyNeedsRestart: () => false,
      restart: (text) => restarts.push(text),
      notify: (text) => notices.push(text),
    },
    (view) => views.push(view),
  );
  return {
    screen,
    staged,
    outcomes,
    switched,
    restarts,
    notices,
    view: () => views.at(-1),
    refreshed: () => refreshed,
    watchers: () => watchers.size,
    set(next: ProfilesState) {
      value = next;
      for (const watcher of [...watchers]) {
        watcher(value);
      }
    },
    hold() {
      gate = new Promise<void>((done) => {
        open = done;
      });
    },
    letGo() {
      open?.();
      gate = undefined;
    },
  };
}

test("s20_22_s20_21_new_profile_checks_the_name_then_stages_it_and_closes", async () => {
  const f = fixture();
  assert.equal(f.view()?.edit, null);
  f.screen.newProfile();
  assert.equal(f.view()?.edit?.title, "New profile");
  await f.screen.save();
  assert.equal(f.view()?.edit?.error, "Give the profile a name.");
  assert.equal(f.staged.length, 0, "nothing is sent with a name that isn't allowed");
  f.screen.typeName("coding");
  assert.equal(f.view()?.edit?.error, null, "typing clears the message");
  await f.screen.save();
  assert.equal(f.view()?.edit?.error, 'There is already a profile called "coding".');
  f.screen.typeName("writing");
  f.screen.tick("coder", true);
  f.screen.tick("qwen4", true);
  await f.screen.save();
  assert.deepEqual(f.staged, [{ kind: "add", name: "writing", models: ["coder", "qwen4"] }]);
  assert.equal(f.view()?.edit, null, "the panel closes once staged");
  assert.ok(f.refreshed() >= 1);
});

test("s20_22_d538_edit_keeps_the_order_and_models_the_tick_list_does_not_show", async () => {
  const f = fixture();
  f.screen.edit("default");
  assert.equal(f.view()?.edit?.title, 'Edit "default"');
  assert.equal(f.view()?.edit?.name, "default");
  f.screen.tick("qwen4", true);
  f.screen.tick("qwen8", false);
  f.screen.tick("qwen8", true);
  f.screen.typeName("everyday");
  assert.match(f.view()?.edit?.warning ?? "", /^This is the profile the Gateway starts with/);
  await f.screen.save();
  assert.deepEqual(f.staged, [{ kind: "change", from: "default", name: "everyday", models: ["whisper", "qwen4", "qwen8"] }]);
});

test("s20_22_s23_3_speech_ticks_follow_the_rule_and_a_local_tick_clears_the_line", async () => {
  const f = fixture({
    ...LIVE,
    inEffect: [{ name: "default", models: ["qwen8", "base", "small"] }],
    speechModels: [
      { name: "base", role: "interim", source: "b" },
      { name: "tiny", role: "interim", source: "t" },
      { name: "small", role: "final", source: "s" },
    ],
  });
  f.screen.edit("default");
  // The old bug https://github.com/cppalliance/runvil-gateway/issues/29: the click is not taken, and the hint says which one goes first.
  f.screen.tick("base", false);
  assert.deepEqual(f.view()?.edit?.speech.map((row) => [row.name, row.on, row.first]), [
    ["base", true, false],
    ["tiny", false, false],
    ["small", true, true],
  ]);
  assert.equal(f.view()?.edit?.hint?.kind, "stop");
  // A local tick takes the line away.
  f.screen.tick("qwen4", true);
  assert.equal(f.view()?.edit?.hint, null);
  // A second fast one takes the first one's place, with a line saying so.
  f.screen.tick("tiny", true);
  assert.equal(f.view()?.edit?.hint?.text, "A profile has only one fast speech model, so tiny takes the place of base.");
  await f.screen.save();
  assert.deepEqual(f.staged, [{ kind: "change", from: "default", name: "default", models: ["qwen8", "tiny", "small", "qwen4"] }]);
});

test("s20_22_s20_21_a_refusal_shows_its_problems_and_a_412_keeps_what_was_typed", async () => {
  const f = fixture();
  f.screen.newProfile();
  f.screen.typeName("writing");
  f.outcomes.push({
    outcome: {
      kind: "refused",
      refusal: { status: 422, code: "config_write_rejected", message: "1 problem(s)", problems: [{ pointer: "/profile/2/models/0", message: "profile \"writing\" names \"x\", which is not a [[local_model]] or [[stt_model]] entry" }] },
    },
    missing: false,
  });
  await f.screen.save();
  assert.deepEqual(f.notices, ["1 problem(s)", "profile \"writing\" names \"x\", which is not a [[local_model]] or [[stt_model]] entry"]);
  assert.equal(f.view()?.edit?.name, "writing", "the panel stays open");
  f.outcomes.push({ outcome: { kind: "stale", message: STALE_WORDS }, missing: false });
  await f.screen.save();
  assert.equal(f.notices.at(-1), STALE_WORDS);
  assert.equal(f.view()?.edit?.name, "writing", "what was typed is kept");
  f.outcomes.push({ outcome: { kind: "unchanged" }, missing: true });
  await f.screen.save();
  assert.equal(f.notices.at(-1), STALE_WORDS, "a profile gone meanwhile is said as a 412");
  assert.notEqual(f.view()?.edit, null);
});

test("s20_22_d538_remove_asks_first_inside_edit", async () => {
  const f = fixture();
  f.screen.edit("coding");
  assert.equal(f.view()?.edit?.question, null);
  f.screen.askRemove();
  assert.equal(f.view()?.edit?.question, 'Remove the profile "coding"? It waits in the orange bar until you apply.');
  f.screen.cancelRemove();
  assert.equal(f.view()?.edit?.question, null);
  assert.equal(f.staged.length, 0, "Cancel removes nothing");
  f.screen.askRemove();
  await f.screen.remove();
  assert.deepEqual(f.staged, [{ kind: "remove", name: "coding" }]);
  assert.equal(f.view()?.edit, null);
});

test("s20_22_c7_3_activate_switches_and_sets_or_clears_the_restart_notice", async () => {
  const f = fixture();
  await f.screen.activate("coding");
  assert.deepEqual(f.switched, ["coding"]);
  assert.deepEqual(f.restarts, ["Restart the Gateway to start profile coding."]);
  await f.screen.activate("default");
  assert.deepEqual(f.restarts.at(-1), null, "back on the running profile: no restart needed");
  await f.screen.activate("broken");
  assert.equal(f.restarts.length, 2, "a refusal changes no notice (its message is shown by the report)");
  assert.ok(f.refreshed() >= 2, "the saved selection is read again");
  assert.equal(restartAfterSwitch("coding", true, false), "Restart the Gateway to start profile coding.");
  assert.equal(restartAfterSwitch("default", false, false), null);
  assert.equal(
    restartAfterSwitch("default", false, true),
    "Restart the Gateway for these changes: Quit it from the tray and start it again.",
    "an Apply still needing a restart keeps its notice",
  );
});

test("s20_22_c12_2_the_saved_selection_naming_no_profile_is_said_once", () => {
  const f = fixture();
  assert.deepEqual(f.notices, []);
  f.set({ ...LIVE, saved: "gone" });
  f.set({ ...LIVE, saved: "gone", running: null });
  assert.deepEqual(f.notices, ['The Gateway will start with no profile next time: there is no profile called "gone" any more. Activate one to choose.']);
  f.set(LIVE);
  f.set({ ...LIVE, saved: "gone" });
  assert.equal(f.notices.length, 2, "said again after it was fixed and broken again");
});

test("s20_22_one_change_at_a_time_and_every_watch_stops_with_the_screen", async () => {
  const f = fixture();
  f.screen.newProfile();
  f.screen.typeName("one");
  f.hold();
  const first = f.screen.save();
  assert.equal(f.view()?.busy, true);
  await f.screen.activate("coding");
  assert.deepEqual(f.switched, [], "nothing else while a change waits");
  f.letGo();
  await first;
  assert.equal(f.view()?.busy, false);
  f.screen.stop();
  assert.equal(f.watchers(), 0);
});

test("s20_22_the_buttons_come_back_after_a_call_that_threw", async () => {
  const f = fixture(LIVE, true);
  f.screen.newProfile();
  f.screen.typeName("writing");
  await assert.rejects(f.screen.save());
  assert.equal(f.view()?.busy, false, "Save is not left greyed");
  await assert.rejects(f.screen.activate("coding"));
  assert.equal(f.view()?.busy, false, "Activate is not left greyed");
});

test("s20_22_until_the_models_are_read_the_panel_says_so_and_save_stages_nothing", async () => {
  const f = fixture({ ...LIVE, known: false, inEffect: [], localModels: [], running: null, saved: null });
  f.screen.newProfile();
  assert.equal(f.view()?.edit?.reading, true);
  f.screen.typeName("writing");
  await f.screen.save();
  assert.deepEqual(f.staged, [], "nothing is staged before the models are read");
  assert.notEqual(f.view()?.edit, null);
  f.set(LIVE);
  assert.equal(f.view()?.edit?.reading, false);
  await f.screen.save();
  assert.deepEqual(f.staged, [{ kind: "add", name: "writing", models: [] }]);
});
