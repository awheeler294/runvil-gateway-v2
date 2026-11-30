// The profiles service (profiles.ts; S-20.22, C-7.1 to C-7.3, S-2.8): the
// four answers read into one plain state (the profiles in effect with their
// models, the staged list, the local models for the tick list, the running
// profile and the saved selection), a bad field never breaking it, the
// store asking only while watched, and a switch read from its answer.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Answer, CONFIG, PENDING, PROFILES, STATUS, profilesStore, readState, readSwitch } from "./profiles.ts";

const LIVE = {
  config: {
    local_model: [
      { name: "qwen", source: "Qwen/Qwen3-4B-GGUF:Q4_K_M" },
      { name: "gemma", path: "D:\\Models\\gemma.gguf" },
      { source: "no name" },
    ],
    profile: [
      { name: "default", models: ["qwen", "gemma"] },
      { name: "coding", models: [] },
      { models: ["qwen"] },
    ],
  },
};

const ANSWERS = {
  profiles: { profiles: ["default", "coding", 7] },
  config: LIVE,
  pending: { pending: false, profile: { active_profile: "coding" } },
  status: { profile: "default" },
};

test("s20_22_c7_1_c7_2_the_profiles_in_effect_with_their_models_the_running_one_and_the_saved_one", () => {
  const state = readState(ANSWERS);
  assert.deepEqual(state, {
    known: true,
    inEffect: [
      { name: "default", models: ["qwen", "gemma"] },
      { name: "coding", models: [] },
    ],
    staged: null,
    localModels: [
      { name: "qwen", source: "Qwen/Qwen3-4B-GGUF:Q4_K_M" },
      { name: "gemma", source: "D:\\Models\\gemma.gguf" },
    ],
    speechModels: [],
    running: "default",
    saved: "coding",
  });
});

test("s20_22_s2_8_the_staged_list_and_its_local_models_come_from_the_staged_edit", () => {
  const pending = {
    pending: true,
    profile: { active_profile: null },
    config: {
      local_model: [{ name: "qwen", source: "q" }, { name: "new-one", source: "n" }],
      profile: [{ name: "default", models: ["qwen", "new-one"] }, { name: "writing", models: ["new-one"] }],
    },
  };
  const state = readState({ ...ANSWERS, pending, status: { profile: null } });
  assert.deepEqual(state?.staged, [
    { name: "default", models: ["qwen", "new-one"] },
    { name: "writing", models: ["new-one"] },
  ]);
  assert.deepEqual(state?.localModels.map((model) => model.name), ["qwen", "new-one"]);
  assert.equal(state?.running, null, "no profile running");
  assert.equal(state?.saved, null, "no profile saved");
  // A profile in effect the settings name without models (or not at all) has none.
  const bare = readState({ ...ANSWERS, config: { config: {} } });
  assert.deepEqual(bare?.inEffect, [
    { name: "default", models: [] },
    { name: "coding", models: [] },
  ]);
  assert.equal(readState({ ...ANSWERS, profiles: { nope: 1 } }), undefined, "no list: not the answer expected");
  assert.equal(readState({ ...ANSWERS, config: { nope: 1 } }), undefined, "no config object");
});

test("s20_22_s23_3_the_speech_models_come_from_the_stt_model_entries_of_the_settings_edited", () => {
  const config = {
    config: {
      ...LIVE.config,
      stt_model: [
        { name: "whisper-base-en", role: "interim", source: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin" },
        { name: "whisper-small-en", role: "final", source: "D:\\Models\\ggml-small.en.bin", sha256: "c6" },
        { name: "odd", role: "both", source: "x" },
        { role: "interim", source: "no name" },
      ],
    },
  };
  assert.deepEqual(readState({ ...ANSWERS, config })?.speechModels, [
    { name: "whisper-base-en", role: "interim", source: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin" },
    { name: "whisper-small-en", role: "final", source: "D:\\Models\\ggml-small.en.bin" },
  ]);
  // While an edit is staged, from the staged settings, as the local models.
  const pending = { pending: true, profile: { active_profile: "default" }, config: { stt_model: [{ name: "whisper-tiny-en", role: "interim", source: "t" }] } };
  assert.deepEqual(readState({ ...ANSWERS, config, pending })?.speechModels, [{ name: "whisper-tiny-en", role: "interim", source: "t" }]);
});

test("s20_22_s20_5_the_store_asks_the_four_routes_only_while_watched", async () => {
  const asked: string[] = [];
  const timers: (() => Promise<void>)[] = [];
  let stopped = 0;
  let unreadable = 0;
  const answers: Record<string, unknown> = {
    [PROFILES]: ANSWERS.profiles,
    [CONFIG]: ANSWERS.config,
    [PENDING]: ANSWERS.pending,
    [STATUS]: ANSWERS.status,
  };
  const store = profilesStore({
    ask(route) {
      asked.push(route);
      return Promise.resolve(answers[route]);
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, 5_000);
      timers.push(task);
      void task();
      return () => {
        stopped += 1;
      };
    },
    unreadable: () => {
      unreadable += 1;
    },
  });
  assert.equal(store.now().known, false);
  assert.equal(timers.length, 0, "nothing is asked before a watcher comes");
  const seen: boolean[] = [];
  const stop = store.watch((now) => seen.push(now.known));
  await store.refresh();
  assert.deepEqual([...new Set(asked)].sort(), [CONFIG, PENDING, PROFILES, STATUS].sort());
  assert.equal(store.now().running, "default");
  assert.deepEqual(seen, [false, true]);
  answers[PROFILES] = "not json";
  await store.refresh();
  assert.equal(unreadable, 1, "an answer that is not the list is said");
  assert.equal(store.now().known, true, "the last good one stays");
  answers[STATUS] = undefined;
  await store.refresh();
  assert.equal(unreadable, 1, "no answer: its reason was already shown");
  stop();
  assert.equal(stopped, 1, "the timer stops with the last watcher");
});

function answer(status: number, body: unknown): Answer {
  return { status, body: JSON.stringify(body), contentType: "application/json" };
}

test("s20_22_c7_3_a_switch_is_read_from_its_answer", () => {
  const reported: (Answer | undefined)[] = [];
  const report = (shown: Answer | undefined): unknown => {
    reported.push(shown);
    return shown !== undefined && shown.status === 200 ? (JSON.parse(shown.body) as unknown) : undefined;
  };
  let unreadable = 0;
  const odd = (): void => {
    unreadable += 1;
  };
  assert.deepEqual(readSwitch(answer(200, { profile: "coding", restart_required: true }), report, odd), {
    kind: "switched",
    restartRequired: true,
  });
  assert.deepEqual(readSwitch(answer(200, { profile: "default", restart_required: false }), report, odd), {
    kind: "switched",
    restartRequired: false,
  });
  // A refusal (404 profile_not_found, 400 switch_failed) is shown as S-20.6 says, by the report.
  const refused = answer(404, { error: { message: "profile \"new\" is not defined; defined profiles: a, b", code: "profile_not_found" } });
  assert.deepEqual(readSwitch(refused, report, odd), { kind: "failed" });
  assert.equal(reported.at(-1), refused);
  assert.deepEqual(readSwitch(answer(200, { profile: "x" }), report, odd), { kind: "failed" });
  assert.equal(unreadable, 1, "a 200 without restart_required is not the answer expected");
  assert.deepEqual(readSwitch(undefined, report, odd), { kind: "failed" });
});
