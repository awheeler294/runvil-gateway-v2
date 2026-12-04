// Loading and unloading from the page (loads.ts, S-20.11): "Load" sends
// `POST /admin/load-model` with the name and nothing else, and asks
// `GET /admin/load-progress` every 0.7 s (only while a screen watches)
// until the load ends: its answer, or, when Workshop stopped waiting for
// the answer (C-8.4), the progress itself. The figure shown never goes
// back and reads 100 % only once ready; a progress error is shown once;
// "Unload" during a load cancels it (S-10.9); the list and the title bar
// are asked again afterwards, waiting a bounded time; no timer remains when
// the last watcher goes. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  type Loads,
  PROGRESS_EVERY_MS,
  REFRESH_WAIT_MS,
  gaveUp,
  loadsStore,
  previewBody,
  readEvicted,
  readFreed,
  readProgress,
  removedText,
  shownProgress,
} from "./loads.ts";

const JSON_TYPE = "application/json";
const ok = (value: unknown) => ({ status: 200, body: JSON.stringify(value), contentType: JSON_TYPE });
const refused = (status: number, message: string) => ({
  status,
  body: JSON.stringify({ error: { message, type: "x", code: "y" } }),
  contentType: JSON_TYPE,
});

test("s20_11_progress_and_evicted_names_never_crash_on_bad_fields", () => {
  assert.deepEqual(readProgress({ model: "m", phase: "downloading", bytes_loaded: 1, bytes_total: 4, fraction: 0.25, error: null }), {
    phase: "downloading",
    fraction: 0.25,
    error: null,
  });
  assert.deepEqual(readProgress({ phase: "failed", fraction: null, error: "out of memory" }), {
    phase: "failed",
    fraction: null,
    error: "out of memory",
  });
  assert.deepEqual(readProgress({ phase: 3, fraction: 7, error: 4 }), { phase: "loading", fraction: 1, error: null });
  assert.deepEqual(readProgress({ fraction: -2 }), { phase: "loading", fraction: 0, error: null });
  assert.deepEqual(readProgress({ fraction: "half" }), { phase: "loading", fraction: null, error: null });
  for (const bad of [undefined, null, 1, "x", []]) {
    assert.equal(readProgress(bad), undefined, JSON.stringify(bad));
  }
  assert.deepEqual(readEvicted({ evicted: ["a", 3, "", "b", null] }), ["a", "b"]);
  for (const bad of [undefined, null, {}, { evicted: "a" }, { evicted: null }]) {
    assert.deepEqual(readEvicted(bad), [], JSON.stringify(bad));
  }
});

test("s20_11_s10_22_the_figure_reads_100_only_when_ready_and_never_goes_back_within_a_phase", () => {
  const read = (phase: string, fraction: number | null) => ({ phase, fraction, error: null });
  // A model loaded before keeps fraction 1.0 until its new load starts (S-10.22).
  assert.deepEqual(shownProgress(null, read("unloaded", 1)), { phase: "unloaded", fraction: null });
  assert.deepEqual(shownProgress(null, read("failed", 1)), { phase: "failed", fraction: null });
  assert.deepEqual(shownProgress(null, read("loading", 0.1)), { phase: "loading", fraction: 0.1 });
  const at40 = shownProgress(null, read("loading", 0.4));
  assert.deepEqual(shownProgress(at40, read("loading", 0.2)), { phase: "loading", fraction: 0.4 }, "never back");
  assert.deepEqual(shownProgress(at40, read("loading", null)), { phase: "loading", fraction: 0.4 });
  assert.deepEqual(shownProgress(at40, read("loading", 0.7)), { phase: "loading", fraction: 0.7 });
  const downloaded = shownProgress(null, read("downloading", 1));
  assert.deepEqual(shownProgress(downloaded, read("loading", 0)), { phase: "loading", fraction: 0 }, "a new phase starts again");
  assert.deepEqual(shownProgress(at40, read("ready", 0.5)), { phase: "ready", fraction: 1 });
});

test("s20_11_an_answer_that_never_came_is_told_from_the_gateways_own_refusal", () => {
  assert.equal(gaveUp({ status: 0, body: "", contentType: null }), true, "no answer");
  assert.equal(gaveUp({ status: 504, body: "Gateway Timeout", contentType: "text/plain" }), true, "Workshop stopped waiting");
  assert.equal(gaveUp({ status: 502, body: "", contentType: null }), true);
  assert.equal(gaveUp(refused(502, "model_load_failed")), false, "the Gateway's own answer");
  assert.equal(gaveUp(refused(409, "busy")), false);
  assert.equal(gaveUp(ok({})), false);
  assert.equal(gaveUp(undefined), false, "not sent: the page may not call");
});

type Answer = { status: number; body: string; contentType: string | null };

/** A store on fake timers and a fake Gateway whose answers the test gives. */
function fakeLoads() {
  const calls: string[] = [];
  const answers = new Map<string, ((value: Answer) => void)[]>();
  const timers = new Map<number, () => Promise<void>>();
  let id = 0;
  const notices: string[] = [];
  const loadedNames: string[] = [];
  const reported: number[] = [];
  let refreshed = 0;
  let refreshHangs = false;
  const limits: (() => void)[] = [];
  const store = loadsStore({
    send(method, path, body) {
      calls.push(`${method} ${path}${body === null ? "" : ` ${body}`}`);
      const key = `${method} ${path}`;
      return new Promise((done) => answers.set(key, [...(answers.get(key) ?? []), done]));
    },
    report(answer) {
      if (answer === undefined) {
        return undefined;
      }
      reported.push(answer.status);
      return answer.status >= 200 && answer.status < 300 ? (JSON.parse(answer.body) as unknown) : undefined;
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, PROGRESS_EVERY_MS);
      id += 1;
      const own = id;
      timers.set(own, task);
      void task();
      return () => timers.delete(own);
    },
    refreshed: () => {
      refreshed += 1;
      return refreshHangs ? new Promise<void>(() => {}) : Promise.resolve();
    },
    limit(work, ms) {
      assert.equal(ms, REFRESH_WAIT_MS);
      return new Promise<void>((done) => {
        limits.push(done);
        void work.then(done);
      });
    },
    notify: (kind, text, extra) => notices.push(`${kind}: ${text}${extra?.aside === undefined ? "" : ` [${extra.aside}]`}`),
    failedLoad: (name, error) => ({ aside: `the log of ${name} for ${error}` }),
    loaded: (name) => loadedNames.push(name),
  });
  return {
    store,
    calls,
    notices,
    loadedNames,
    reported,
    timers: () => timers.size,
    refreshed: () => refreshed,
    hangRefresh() {
      refreshHangs = true;
    },
    /** Ends every bounded wait as its time limit would. */
    timeLimitPasses() {
      for (const done of limits.splice(0)) {
        done();
      }
    },
    async answer(key: string, value: Answer) {
      const waiting = answers.get(key) ?? [];
      answers.set(key, []);
      for (const done of waiting) {
        done(value);
      }
      await settle();
    },
    tick: async () => {
      for (const task of timers.values()) {
        void task();
      }
      await settle();
    },
  };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 12; i += 1) {
    await Promise.resolve();
  }
}

const PROGRESS = "GET /admin/load-progress?model=Qwen%2FQwen3-4B-GGUF%3AQ4_K_M";
const POST_LOAD = "POST /admin/load-model";
const POST_UNLOAD = "POST /admin/unload-model";
const NAME = "Qwen/Qwen3-4B-GGUF:Q4_K_M";
const progress = (phase: string, fraction: number | null, error: string | null = null) =>
  ok({ model: NAME, phase, bytes_loaded: 0, bytes_total: 0, fraction, error });

test("s20_11_load_sends_only_the_name_and_follows_progress_until_the_answer", async () => {
  const fake = fakeLoads();
  const heard: Loads[] = [];
  const stop = fake.store.watch((now) => heard.push(now));
  const loading = fake.store.load(NAME);
  assert.deepEqual(fake.calls, [`${POST_LOAD} {"model":"${NAME}"}`, PROGRESS]);
  assert.deepEqual(fake.store.now(), { [NAME]: { kind: "load", progress: null, cancelling: false } });
  await fake.answer(PROGRESS, progress("unloaded", 1));
  assert.deepEqual(fake.store.now()[NAME], { kind: "load", progress: { phase: "unloaded", fraction: null }, cancelling: false });
  await fake.tick();
  await fake.answer(PROGRESS, progress("loading", 0.42));
  assert.deepEqual(fake.store.now()[NAME], { kind: "load", progress: { phase: "loading", fraction: 0.42 }, cancelling: false });
  void fake.store.load(NAME);
  assert.equal(fake.calls.filter((call) => call.startsWith("POST")).length, 1, "a second press sends nothing");

  await fake.answer(POST_LOAD, ok({ status: "loaded", model: NAME, evicted: ["other", "second"] }));
  await loading;
  assert.equal(fake.timers(), 0, "progress is no longer asked after the answer");
  assert.deepEqual(fake.notices, ["success: Unloaded other, second to make room."]);
  assert.equal(fake.refreshed(), 1, "the list and the title bar are asked again");
  assert.deepEqual(fake.store.now(), {});
  assert.deepEqual(heard.at(-1), {});
  stop();
});

test("s20_11_when_workshop_stops_waiting_the_load_is_followed_by_its_progress_without_a_false_alarm", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load(NAME);
  await fake.answer(PROGRESS, progress("loading", 0.3));
  await fake.answer(POST_LOAD, { status: 504, body: "Gateway Timeout", contentType: "text/plain" });
  assert.deepEqual(fake.reported.filter((status) => status !== 200), [], "the answer that never came is not reported");
  assert.equal(fake.timers(), 1, "progress is still asked");
  assert.equal(fake.store.now()[NAME]?.kind, "load");
  await fake.tick();
  await fake.answer(PROGRESS, progress("loading", 0.8));
  assert.deepEqual(fake.store.now()[NAME], { kind: "load", progress: { phase: "loading", fraction: 0.8 }, cancelling: false });
  await fake.tick();
  await fake.answer(PROGRESS, progress("ready", 1));
  await loading;
  assert.equal(fake.timers(), 0);
  assert.equal(fake.refreshed(), 1);
  assert.deepEqual(fake.store.now(), {});
  assert.deepEqual(fake.notices, []);
  stop();
});

test("s20_11_a_load_followed_by_progress_that_fails_shows_its_error", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load(NAME);
  await fake.answer(PROGRESS, progress("loading", 0.1));
  await fake.answer(POST_LOAD, { status: 0, body: "", contentType: null });
  await fake.tick();
  await fake.answer(PROGRESS, progress("failed", null, "out of memory"));
  await loading;
  assert.deepEqual(fake.notices, [`error: out of memory [the log of ${NAME} for out of memory]`], "with its link (decision 538)");
  assert.deepEqual(fake.store.now(), {});
  stop();
});

test("s20_36_a_load_that_failed_shows_its_error_with_the_link_to_its_log", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load("m");
  const error = 'model "m": llama-server exited during load (exit code: 1). Last output:\nout of memory';
  await fake.answer(POST_LOAD, {
    status: 502,
    body: JSON.stringify({ error: { message: error, type: "server_error", code: "model_load_failed" } }),
    contentType: JSON_TYPE,
  });
  await loading;
  assert.deepEqual(fake.notices, [`error: ${error} [the log of m for ${error}]`]);
  assert.deepEqual(fake.reported, [502], "read as S-20.6 says too (the same words are shown once)");
  stop();
});

test("s20_11_a_refused_load_says_nothing_more_and_still_refreshes", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load("m");
  await fake.answer(POST_LOAD, refused(409, "busy"));
  await loading;
  assert.deepEqual(fake.reported, [409], "the refusal's own message is shown by the reading (S-20.6)");
  assert.deepEqual(fake.notices, []);
  assert.equal(fake.refreshed(), 1);
  assert.deepEqual(fake.store.now(), {});
  stop();
});

test("s20_6_a_progress_error_is_shown_once_not_every_0_7_seconds", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load(NAME);
  for (let i = 0; i < 4; i += 1) {
    await fake.answer(PROGRESS, refused(404, "The model does not exist."));
    await fake.tick();
  }
  assert.deepEqual(fake.reported, [404], "reported the first time only");
  await fake.answer(PROGRESS, progress("loading", 0.5));
  await fake.answer(POST_LOAD, ok({ evicted: [] }));
  await loading;
  stop();
});

test("s20_11_a_list_that_never_answers_does_not_leave_the_button_stuck", async () => {
  const fake = fakeLoads();
  fake.hangRefresh();
  const loading = fake.store.load("m");
  await fake.answer(POST_LOAD, ok({ evicted: [] }));
  assert.equal(fake.store.now()["m"]?.kind, "load", "waits for the list a while");
  fake.timeLimitPasses();
  await loading;
  assert.deepEqual(fake.store.now(), {}, "then the button can be used again");
  const unloading = fake.store.unload("m");
  await fake.answer(POST_UNLOAD, ok({}));
  fake.timeLimitPasses();
  await unloading;
  assert.deepEqual(fake.store.now(), {});
});

test("s20_11_unload_sends_only_the_name_then_refreshes", async () => {
  const fake = fakeLoads();
  const unloading = fake.store.unload("m");
  assert.deepEqual(fake.store.now(), { m: { kind: "unload" } });
  assert.deepEqual(fake.calls, [`${POST_UNLOAD} {"model":"m"}`]);
  void fake.store.unload("m");
  assert.equal(fake.calls.length, 1, "a second press sends nothing");
  await fake.answer(POST_UNLOAD, ok({ status: "unloaded", model: "m", was_loaded: true }));
  await unloading;
  assert.equal(fake.refreshed(), 1);
  assert.deepEqual(fake.store.now(), {});
  assert.equal(fake.timers(), 0);
});

test("s10_9_s20_11_unload_during_a_load_cancels_it", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load("m");
  const cancelling = fake.store.unload("m");
  assert.deepEqual(fake.store.now()["m"], { kind: "load", progress: null, cancelling: true });
  assert.ok(fake.calls.includes(`${POST_UNLOAD} {"model":"m"}`));
  void fake.store.unload("m");
  assert.equal(fake.calls.filter((call) => call.startsWith(POST_UNLOAD)).length, 1, "a second press sends nothing");
  await fake.answer(POST_UNLOAD, ok({ status: "unloaded", model: "m", was_loaded: true }));
  await cancelling;
  await fake.answer(POST_LOAD, refused(409, "The load was cancelled."));
  await loading;
  assert.deepEqual(fake.store.now(), {});
  assert.equal(fake.timers(), 0);
  stop();
});

test("s20_5_load_progress_is_asked_only_while_a_screen_watches_and_no_timer_remains_after", async () => {
  const fake = fakeLoads();
  const loading = fake.store.load("m");
  assert.equal(fake.timers(), 0, "no screen watches: progress is not asked");
  const stop = fake.store.watch(() => {});
  assert.equal(fake.timers(), 1, "a screen watches: progress is asked");
  stop();
  assert.equal(fake.timers(), 0, "the screen closed: no timer remains");
  const again = fake.store.watch(() => {});
  assert.equal(fake.timers(), 1, "watched again while still loading");
  await fake.answer(POST_LOAD, ok({ evicted: [] }));
  await loading;
  assert.equal(fake.timers(), 0);
  again();
  assert.equal(fake.timers(), 0);
});

test("s20_12_s20_13_removal_figures_and_the_preview_body_never_crash_on_bad_fields", () => {
  assert.equal(readFreed({ removed: "m", freed_bytes: 1_500_000_000 }), 1_500_000_000);
  assert.equal(readFreed({ freed_bytes: 0 }), 0);
  for (const bad of [undefined, null, {}, { freed_bytes: -1 }, { freed_bytes: "1" }, { freed_bytes: Number.NaN }]) {
    assert.equal(readFreed(bad), undefined, JSON.stringify(bad));
  }
  assert.equal(removedText("Qwen3-4B-GGUF", 2_497_281_120), "Removed Qwen3-4B-GGUF: 2.5 GB freed");
  assert.equal(previewBody(NAME), JSON.stringify({ repo: "Qwen/Qwen3-4B-GGUF", version: "Q4_K_M" }));
  for (const none of [null, "plain", ":Q4", "a/b:"]) {
    assert.equal(previewBody(none), null, String(none));
  }
});

test("s20_12_remove_sends_only_the_name_says_what_it_freed_and_asks_the_list_again", async () => {
  const fake = fakeLoads();
  const seen: Loads[] = [];
  const stop = fake.store.watch((now) => seen.push(now));
  const removing = fake.store.remove(NAME, "Qwen3-4B-GGUF");
  assert.deepEqual(fake.store.now()[NAME], { kind: "remove" });
  void fake.store.remove(NAME, "Qwen3-4B-GGUF");
  void fake.store.load(NAME);
  assert.deepEqual(fake.calls, [`POST /admin/library/remove ${JSON.stringify({ model: NAME })}`], "sent once, nothing else meanwhile");
  await fake.answer("POST /admin/library/remove", ok({ removed: NAME, freed_bytes: 2_497_281_120 }));
  await removing;
  assert.deepEqual(fake.notices, ["success: Removed Qwen3-4B-GGUF: 2.5 GB freed"]);
  assert.equal(fake.refreshed(), 1, "the list and the free space are asked again");
  assert.equal(fake.store.now()[NAME], undefined);
  stop();
});

test("s20_12_a_refused_removal_is_reported_and_claims_nothing", async () => {
  const fake = fakeLoads();
  const removing = fake.store.remove(NAME, "Qwen3-4B-GGUF");
  await fake.answer("POST /admin/library/remove", refused(409, "it is answering"));
  await removing;
  assert.deepEqual(fake.reported, [409], "shown as S-20.6 says");
  assert.deepEqual(fake.notices, [], "no green notice");
  assert.equal(fake.refreshed(), 1);
  assert.equal(fake.store.now()[NAME], undefined, "its buttons work again");
});

test("s20_6_s20_11_a_good_load_clears_that_models_own_failure_notice_and_a_failed_one_does_not", async () => {
  // The owner's decision (2026-12-04, beyond the spec; SPEC-QUESTIONS row 90).
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const failing = fake.store.load("m");
  await fake.answer(POST_LOAD, { status: 502, body: JSON.stringify({ error: { message: "out of memory", type: "server_error", code: "model_load_failed" } }), contentType: JSON_TYPE });
  await failing;
  assert.deepEqual(fake.loadedNames, [], "a failed load clears nothing");
  const loading = fake.store.load("m");
  await fake.answer(POST_LOAD, ok({ status: "loaded", model: "m", evicted: [] }));
  await loading;
  assert.deepEqual(fake.loadedNames, ["m"]);
  stop();
});

test("s20_6_s20_11_a_load_seen_ready_by_its_progress_clears_that_models_failure_notice", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load(NAME);
  await fake.answer(POST_LOAD, { status: 0, body: "", contentType: null });
  await fake.tick();
  await fake.answer(PROGRESS, progress("loading", 0.5));
  await fake.tick();
  await fake.answer(PROGRESS, progress("ready", 1));
  await loading;
  assert.ok(fake.loadedNames.length > 0 && fake.loadedNames.every((name) => name === NAME), "only this model (asking twice is harmless)");
  stop();
});

test("s20_6_s20_11_a_stale_ready_from_an_earlier_load_clears_nothing", async () => {
  const fake = fakeLoads();
  const stop = fake.store.watch(() => {});
  const loading = fake.store.load(NAME);
  await fake.answer(POST_LOAD, { status: 0, body: "", contentType: null });
  await fake.tick();
  await fake.answer(PROGRESS, progress("ready", 1));
  await loading;
  assert.deepEqual(fake.loadedNames, [], "no loading seen: the ready is the earlier load's");
  stop();
});
