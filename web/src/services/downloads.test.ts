// The downloads' store (downloads.ts, S-20.8, S-20.18): `GET /admin/downloads`
// read without crashing on a bad field; asked every second while a row runs,
// else every 5 seconds, only while watched; the title bar's roll-up; a
// notice when a job this page saw running ends; starting and cancelling,
// with `download-started` announced. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  type DownloadRow,
  type DownloadsDeps,
  DOWNLOADS,
  downloadsStore,
  dueToAsk,
  endings,
  percentOf,
  readDownloads,
  rollup,
  runningFor,
} from "./downloads.ts";

/** An answer as the page's calls give it. */
type Answer = NonNullable<Awaited<ReturnType<DownloadsDeps["send"]>>>;

const ROW: DownloadRow = {
  id: 1,
  source: "Qwen/Qwen3-4B-GGUF:Q4_K_M",
  status: "running",
  error: null,
  fraction: 0.25,
  model: null,
  startedBy: "download",
};

test("s20_8_s18_16_the_download_list_is_read_without_crashing", () => {
  assert.deepEqual(
    readDownloads({
      downloads: [
        { id: 1, source: "Qwen/Qwen3-4B-GGUF:Q4_K_M", status: "running", error: null, fraction: 0.25, model: null, started_by: "download", bytes_done: 1 },
        { id: null, source: "a/b:Q8_0", status: "running", fraction: 7, started_by: "load", model: "b" },
        { id: 3, source: "c/d:Q2_K", status: "failed", error: "no space", fraction: -1 },
        null,
        { id: 4 },
        { id: "5", source: "e/f:Q2_K", status: "done" },
        { id: 1.5, source: "e/f:Q2_K", status: 3 },
      ],
    }),
    [
      ROW,
      { id: null, source: "a/b:Q8_0", status: "running", error: null, fraction: 1, model: "b", startedBy: "load" },
      { id: 3, source: "c/d:Q2_K", status: "failed", error: "no space", fraction: 0, model: null, startedBy: "download" },
      { id: null, source: "e/f:Q2_K", status: "done", error: null, fraction: null, model: null, startedBy: "download" },
      { id: null, source: "e/f:Q2_K", status: "", error: null, fraction: null, model: null, startedBy: "download" },
    ],
  );
  for (const bad of [undefined, null, 3, [], {}, { downloads: {} }]) {
    assert.equal(readDownloads(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_8_asked_every_second_while_a_row_runs_else_every_5_seconds", () => {
  assert.equal(dueToAsk([ROW], 999), false);
  assert.equal(dueToAsk([ROW], 1_000), true);
  assert.equal(dueToAsk([{ ...ROW, status: "done" }], 4_999), false);
  assert.equal(dueToAsk([], 5_000), true);
});

test("s20_8_the_title_bars_roll_up_of_running_downloads", () => {
  assert.equal(rollup([]), null);
  assert.equal(rollup([{ ...ROW, status: "done" }]), null);
  assert.deepEqual(rollup([ROW]), { label: "Qwen/Qwen3-4B-GGUF:Q4_K_M", whole: null, percent: 25 });
  const long = "unsloth/Qwen3-Coder-30B-A3B-Instruct-GGUF:UD-Q4_K_XL";
  assert.deepEqual(rollup([{ ...ROW, source: long }]), { label: `${long.slice(0, 26)}…`, whole: long, percent: 25 });
  assert.deepEqual(rollup([ROW, { ...ROW, id: 2, fraction: null }, { ...ROW, id: 3, status: "failed" }]), {
    label: "2 downloads",
    whole: null,
    percent: 12,
  });
  assert.equal(percentOf(null), 0);
  assert.equal(percentOf(0.999), 99);
  assert.equal(percentOf(1), 100);
});

test("s20_16_s20_18_a_versions_running_row_is_found_by_its_source", () => {
  const rows = [{ ...ROW, status: "cancelled" }, { ...ROW, id: 2, source: "qwen/qwen3-4b-gguf:q4_k_m" }];
  assert.equal(runningFor(rows, "Qwen/Qwen3-4B-GGUF:Q4_K_M")?.id, 2);
  assert.equal(runningFor(rows, "Qwen/Qwen3-4B-GGUF:Q8_0"), undefined);
});

test("s20_8_s20_18_a_notice_when_a_job_seen_running_ends", () => {
  const first = endings(new Set(), [ROW, { ...ROW, id: 9, status: "done" }]);
  assert.deepEqual(first.notices, [], "a job never seen running gives no notice");
  assert.deepEqual([...first.seen], [1]);
  const done = endings(new Set([1, 2, 3, 4]), [
    { ...ROW, status: "done" },
    { ...ROW, id: 2, status: "failed", error: "not enough space" },
    { ...ROW, id: 3, status: "cancelled" },
    { ...ROW, id: 4, status: "failed", error: null },
  ]);
  assert.deepEqual(done.notices, [
    { kind: "success", text: "Download finished: Qwen/Qwen3-4B-GGUF:Q4_K_M" },
    { kind: "error", text: "Download failed: not enough space" },
    { kind: "error", text: "Download cancelled" },
    { kind: "error", text: "Download failed: Qwen/Qwen3-4B-GGUF:Q4_K_M" },
  ]);
  assert.deepEqual([...done.seen], []);
});

/** A fake page: its calls, timers and clock. */
function fakeDeps(answers: Answer[]) {
  const sent: string[] = [];
  const notices: string[] = [];
  const announced: string[] = [];
  let ends = 0;
  let time = 0;
  let task: (() => Promise<void>) | undefined;
  let timers = 0;
  const deps: DownloadsDeps = {
    async send(method, path, body) {
      sent.push(`${method} ${path}${body === null ? "" : ` ${body}`}`);
      return answers.shift() ?? { status: 200, body: JSON.stringify({ downloads: [] }), contentType: "application/json" };
    },
    report: (answer) => (answer !== undefined && answer.status < 300 ? JSON.parse(answer.body) : undefined),
    every(_ms, run) {
      task = run;
      timers += 1;
      return () => {
        timers -= 1;
        task = undefined;
      };
    },
    now: () => time,
    notify: (kind, text) => notices.push(`${kind}: ${text}`),
    ended: () => {
      ends += 1;
    },
    announce: (action) => announced.push(action),
  };
  return {
    deps,
    sent,
    notices,
    announced,
    ends: () => ends,
    timers: () => timers,
    async tick(ms: number) {
      time += ms;
      await task?.();
    },
  };
}

const json = (status: number, body: unknown): Answer => ({ status, body: JSON.stringify(body), contentType: "application/json" });

test("s20_8_s20_18_the_store_asks_only_while_watched_and_tells_ended_jobs", async () => {
  const fake = fakeDeps([json(200, { downloads: [ROW] }), json(200, { downloads: [{ ...ROW, status: "done", fraction: 1 }] })]);
  const store = downloadsStore(fake.deps);
  assert.equal(fake.timers(), 0, "nothing runs before a watcher");
  const seen: number[] = [];
  const stop = store.watch((now) => seen.push(now.rows.length));
  assert.equal(fake.timers(), 1);
  await fake.tick(0);
  assert.equal(store.now().rows[0]?.status, "running");
  await fake.tick(500);
  assert.equal(fake.sent.length, 1, "not asked again within a second while running");
  await fake.tick(500);
  assert.deepEqual(fake.sent, [`GET ${DOWNLOADS}`, `GET ${DOWNLOADS}`]);
  assert.deepEqual(fake.notices, ["success: Download finished: Qwen/Qwen3-4B-GGUF:Q4_K_M"]);
  assert.equal(fake.ends(), 1, "the list and the pills are asked again");
  stop();
  assert.equal(fake.timers(), 0, "no timer after the last watcher goes");
});

test("s20_18_s20_4_starting_and_cancelling_a_download", async () => {
  const fake = fakeDeps([
    json(202, { ...ROW, started_by: "download" }),
    json(200, { downloads: [ROW] }),
    json(200, { cancelled: true, id: 1 }),
    json(200, { downloads: [{ ...ROW, status: "cancelled" }] }),
  ]);
  const store = downloadsStore(fake.deps);
  const stop = store.watch(() => undefined);
  const started = store.start("Qwen/Qwen3-4B-GGUF:Q4_K_M");
  assert.deepEqual(store.now().starting, ["qwen/qwen3-4b-gguf:q4_k_m"], "the button waits for the answer");
  await store.start("qwen/qwen3-4b-gguf:Q4_K_M");
  await started;
  assert.deepEqual(store.now().starting, []);
  assert.deepEqual(fake.announced, ["download-started"]);
  await store.cancel(1);
  assert.deepEqual(fake.sent, [
    `POST /admin/downloads {"source":"Qwen/Qwen3-4B-GGUF:Q4_K_M"}`,
    `GET ${DOWNLOADS}`,
    "DELETE /admin/downloads/1",
    `GET ${DOWNLOADS}`,
  ]);
  assert.deepEqual(fake.notices, ["error: Download cancelled"]);
  stop();
});

test("s20_18_a_refused_start_announces_nothing", async () => {
  const fake = fakeDeps([json(409, { error: { message: "busy", type: "invalid_request_error", code: "model_load_in_progress" } })]);
  const store = downloadsStore(fake.deps);
  await store.start("a/b:Q8_0");
  assert.deepEqual(fake.announced, []);
  assert.deepEqual(store.now().starting, []);
});

test("s20_8_s20_18_a_job_gone_from_the_list_is_forgotten_so_no_stale_notice_comes", () => {
  const after = endings(new Set([1, 7]), [{ ...ROW, id: 7, status: "running" }]);
  assert.deepEqual([...after.seen], [7], "job 1 is no longer listed (a restart numbers jobs afresh)");
  assert.deepEqual(endings(after.seen, [{ ...ROW, id: 1, status: "done" }]).notices, [], "a new job 1 is not the old one");
});

test("s20_8_s20_18_while_a_download_runs_it_is_followed_on_any_screen_then_asking_stops", async () => {
  const fake = fakeDeps([json(200, { downloads: [ROW] }), json(200, { downloads: [{ ...ROW, status: "failed", error: "no space" }] })]);
  const store = downloadsStore(fake.deps);
  const stop = store.watch(() => undefined);
  await fake.tick(0);
  stop();
  assert.equal(fake.timers(), 1, "still asked while it runs, with no screen watching");
  await fake.tick(1_000);
  assert.deepEqual(fake.notices, ["error: Download failed: no space"]);
  assert.equal(fake.timers(), 0, "nothing is asked once none runs and no one watches");
  const again = store.watch(() => undefined);
  await fake.tick(5_000);
  assert.deepEqual(fake.notices, ["error: Download failed: no space"], "shown once, never again");
  again();
});

test("s20_18_cancel_cannot_be_pressed_again_until_the_list_is_asked_again", async () => {
  const fake = fakeDeps([json(200, { cancelled: true, id: 1 }), json(200, { downloads: [{ ...ROW, status: "cancelled" }] })]);
  const store = downloadsStore(fake.deps);
  const cancelled = store.cancel(1);
  assert.deepEqual(store.now().cancelling, [1]);
  await store.cancel(1);
  await cancelled;
  assert.deepEqual(store.now().cancelling, []);
  assert.equal(fake.sent.filter((one) => one.startsWith("DELETE")).length, 1, "sent once");
});
