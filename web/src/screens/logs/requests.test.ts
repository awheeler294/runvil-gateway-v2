// The Requests tab's controller (requests.ts; S-21.21 to S-21.23, the
// approved sketch sketches/logs.html, decision 538): inside Workshop's
// panel only the one line and no call; in a browser the monitor read now
// and every 2 seconds, the rows with the first line of each prompt, a row
// opened and read again while it runs, "Clear finished" asking first, a
// row whose local model failed linking to its log, the note for online
// models, and closing stopping every timer. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type LocalModel, type LogTarget, PANEL_LINE, REFRESH_MS, type RequestsDeps, type RequestsView, openRequests } from "./requests.ts";

const ROW = {
  id: "mon-a",
  route: "/v1/chat/completions",
  method: "POST",
  model: "qwen",
  with_key: true,
  kind: "request",
  status: "completed",
  started_at: 1795000000.125,
  updated_at: 1795000002.5,
  finished_at: 1795000002.5,
  duration_ms: 2375,
  prompt_preview: "system: Answer briefly.\n\nuser: What is <b>bold</b>?",
  reply_preview: "Paris.",
  prompt_truncated: false,
  reply_truncated: false,
  prompt_tokens: 24,
  completion_tokens: 3,
  total_tokens: 27,
  tokens_per_second: 41.5,
  prompt_tokens_per_second: 910.2,
  decode_ms: 72.3,
  first_token_ms: 180,
  stop_reason: "stop",
  error: null,
};

const RUNNING = { ...ROW, id: "mon-b", status: "running", finished_at: null, completion_tokens: null, total_tokens: 24, tokens_per_second: null, prompt_tokens_per_second: null, decode_ms: null, stop_reason: null };
const FAILED = { ...ROW, id: "mon-c", model: "gemma", status: "error", prompt_tokens: null, completion_tokens: null, total_tokens: null, tokens_per_second: null, prompt_tokens_per_second: null, decode_ms: null, first_token_ms: null, stop_reason: null, error: 'model "gemma": llama-server exited during load (exit code: 1). Last output:\nout of memory' };
const ONLINE = { ...ROW, id: "mon-d", model: "openai/gpt-4o-mini", tokens_per_second: null, prompt_tokens_per_second: null, decode_ms: null };

function monitor(entries: unknown[], extra: Record<string, unknown> = {}) {
  return {
    status: "generating",
    server_time: 1795000010.0,
    active_model: "qwen",
    context_length: 32768,
    active_requests: 1,
    queue: { capacity: 4, active: 1, queued: 0, free: 3 },
    enabled: true,
    entries,
    ...extra,
  };
}

const GEMMA_ERROR = 'model "gemma": llama-server exited during load (exit code: 1). Last output:\nout of memory';

function standIns() {
  const asked: string[] = [];
  const timers: { ms: number; task: () => Promise<void>; stopped: boolean }[] = [];
  const opened: LogTarget[] = [];
  const answers = { list: monitor([RUNNING, ROW, FAILED, ONLINE]) as unknown, one: new Map<string, unknown>() };
  let models: ((now: readonly LocalModel[] | null) => void) | undefined;
  let watching = 0;
  const deps: RequestsDeps = {
    list: () => {
      asked.push("GET /admin/requests");
      return Promise.resolve(answers.list);
    },
    one: (id) => {
      asked.push(`GET ${id}`);
      return Promise.resolve(answers.one.get(id));
    },
    clear: () => {
      asked.push("DELETE /admin/requests");
      answers.list = monitor([RUNNING]);
      return Promise.resolve(true);
    },
    every: (ms, task) => {
      const timer = { ms, task, stopped: false };
      timers.push(timer);
      void task();
      return () => {
        timer.stopped = true;
      };
    },
    models: (watcher) => {
      watching += 1;
      models = watcher;
      watcher(null);
      return () => {
        watching -= 1;
      };
    },
    openLog: (target) => opened.push(target),
  };
  return {
    deps,
    asked,
    timers,
    opened,
    answers,
    watching: () => watching,
    tellModels: (now: readonly LocalModel[]) => models?.(now),
    tick: async () => {
      for (const timer of timers.filter((one) => !one.stopped)) {
        await timer.task();
      }
      await settle();
    },
  };
}

const settle = () => new Promise((done) => setTimeout(done, 0));

type Shown = Extract<RequestsView, { kind: "shown" }>;

function last(views: RequestsView[]): Shown {
  const view = views[views.length - 1];
  assert.ok(view !== undefined && view.kind === "shown", JSON.stringify(view));
  return view;
}

test("s21_2_s20_36_inside_workshops_panel_only_the_one_line_and_no_call", async () => {
  const stand = standIns();
  const views: RequestsView[] = [];
  const screen = openRequests("panel", stand.deps, (view) => views.push(view));
  screen.visible(true);
  screen.open("mon-a");
  await screen.clear();
  await settle();
  assert.deepEqual(views, [{ kind: "panel", line: PANEL_LINE }]);
  assert.deepEqual(stand.asked, []);
  assert.equal(stand.timers.length, 0);
  assert.equal(stand.watching(), 0);
});

test("s21_21_the_monitor_read_every_2_seconds_with_the_first_line_of_each_prompt", async () => {
  const stand = standIns();
  const views: RequestsView[] = [];
  const screen = openRequests("browser", stand.deps, (view) => views.push(view));
  await settle();
  assert.equal(stand.timers[0]?.ms, REFRESH_MS);
  assert.equal(REFRESH_MS, 2_000);
  const view = last(views);
  assert.equal(view.count, 4);
  assert.deepEqual(view.status, { words: "Generating", tone: "acc" });
  assert.equal(view.model, "qwen");
  assert.equal(view.context, "32,768");
  assert.deepEqual(view.queue, { running: 1, waiting: 0, free: 3 });
  assert.equal(view.recording, true);
  assert.deepEqual(
    view.rows.map((row) => [row.id, row.preview, row.statusWords, row.time, row.tokens, row.speed, row.from]),
    [
      ["mon-b", "user: What is <b>bold</b>?", "Running", "2.4 s", "24 → —", "—", "A program with the key"],
      ["mon-a", "user: What is <b>bold</b>?", "Done", "2.4 s", "24 → 3", "41.5 /s", "A program with the key"],
      ["mon-c", "user: What is <b>bold</b>?", "Failed", "2.4 s", "—", "—", "A program with the key"],
      ["mon-d", "user: What is <b>bold</b>?", "Done", "2.4 s", "24 → 3", "—", "A program with the key"],
    ],
  );
  stand.answers.list = monitor([], { status: "idle", active_model: null, context_length: null, queue: null, enabled: false });
  await stand.tick();
  const idle = last(views);
  assert.deepEqual(idle.status, { words: "Idle", tone: "" });
  assert.equal(idle.model, null);
  assert.equal(idle.queue, null);
  assert.equal(idle.recording, false);
  assert.equal(idle.empty, "No requests recorded yet.");
  screen.stop();
  assert.ok(stand.timers.every((timer) => timer.stopped), "closing stops the timer");
});

test("s21_22_a_row_opened_shows_its_prompt_and_reply_and_is_read_again_while_it_runs", async () => {
  const stand = standIns();
  stand.answers.one.set("mon-b", { ...RUNNING, reply: "Amber and", prompt: "system: x\n\nuser: <b>hi</b>" });
  const views: RequestsView[] = [];
  const screen = openRequests("browser", stand.deps, (view) => views.push(view));
  await settle();
  screen.open("mon-b");
  await settle();
  let detail = last(views).rows[0]?.detail;
  assert.equal(detail?.prompt, "system: x\n\nuser: <b>hi</b>");
  assert.equal(detail?.reply, "Amber and");
  assert.equal(detail?.writing, true, "still writing");
  stand.answers.one.set("mon-b", { ...RUNNING, status: "completed", reply: "Amber and crimson", prompt: null, prompt_truncated: true, reply_truncated: true });
  stand.answers.list = monitor([{ ...RUNNING, status: "completed" }]);
  await stand.tick();
  detail = last(views).rows[0]?.detail;
  assert.equal(detail?.reply, "Amber and crimson");
  assert.equal(detail?.writing, false);
  assert.equal(detail?.prompt, ROW.prompt_preview, "the preview when the full prompt was let go");
  assert.equal(detail?.promptLetGo, true);
  assert.equal(detail?.replyCut, true);
  const asks = stand.asked.filter((one) => one === "GET mon-b").length;
  await stand.tick();
  assert.equal(stand.asked.filter((one) => one === "GET mon-b").length, asks, "a finished row is not read again");
  screen.open("mon-b");
  assert.equal(last(views).rows[0]?.detail, null, "closed again");
  screen.stop();
});

test("s21_23_clear_finished_asks_first_then_drops_the_finished_rows", async () => {
  const stand = standIns();
  const views: RequestsView[] = [];
  const screen = openRequests("browser", stand.deps, (view) => views.push(view));
  await settle();
  screen.askClear();
  assert.equal(last(views).question, "Clear the 3 finished requests? Their prompts and replies are gone for good. Requests still running stay.");
  screen.cancelClear();
  assert.equal(last(views).question, null);
  assert.ok(!stand.asked.includes("DELETE /admin/requests"), "Cancel sends nothing");
  screen.askClear();
  await screen.clear();
  await settle();
  assert.ok(stand.asked.includes("DELETE /admin/requests"));
  assert.equal(last(views).question, null);
  assert.deepEqual(last(views).rows.map((row) => row.id), ["mon-b"], "read again: running rows stay");
  screen.stop();
});

test("s20_36_a_row_whose_local_model_failed_links_to_its_log_and_an_online_one_says_it_has_no_speeds", async () => {
  const stand = standIns();
  stand.answers.one.set("mon-c", { ...FAILED, reply: "", prompt: "user: hi" });
  stand.answers.one.set("mon-d", { ...ONLINE, reply: "Salt & Crumb", prompt: "user: hi" });
  stand.answers.one.set("mon-a", { ...ROW, reply: "Paris.", prompt: "user: hi" });
  const views: RequestsView[] = [];
  const screen = openRequests("browser", stand.deps, (view) => views.push(view));
  await settle();
  assert.equal(stand.watching(), 0, "the local models are watched only while the tab shows");
  screen.visible(true);
  assert.equal(stand.watching(), 1);
  stand.tellModels([
    { name: "qwen", state: "ready", error: null },
    { name: "gemma", state: "failed", error: GEMMA_ERROR },
  ]);
  screen.open("mon-c");
  await settle();
  let detail = last(views).rows.find((row) => row.id === "mon-c")?.detail;
  assert.equal(detail?.error, FAILED.error);
  assert.equal(detail?.link, "Open its log");
  assert.equal(detail?.noReply, true);
  screen.openLog("mon-c");
  assert.deepEqual(stand.opened, [{ kind: "model", name: "gemma", quoted: ["out of memory"] }]);
  // Another error of the same failed model that is not a load failure: no link.
  const other = { ...FAILED, id: "mon-e", error: "The model server took too long to send its first word." };
  stand.answers.list = monitor([RUNNING, ROW, FAILED, ONLINE, other]);
  stand.answers.one.set("mon-e", { ...other, reply: "", prompt: "user: hi" });
  await stand.tick();
  screen.open("mon-e");
  await settle();
  assert.equal(last(views).rows.find((row) => row.id === "mon-e")?.detail?.link, null, "only a row whose own error is a load failure links");
  screen.openLog("mon-e");
  assert.equal(stand.opened.length, 1);
  screen.open("mon-d");
  await settle();
  detail = last(views).rows.find((row) => row.id === "mon-d")?.detail;
  assert.equal(detail?.online, true, "a finished row with no speeds whose model is not local");
  assert.equal(detail?.link, null);
  screen.open("mon-a");
  await settle();
  detail = last(views).rows.find((row) => row.id === "mon-a")?.detail;
  assert.equal(detail?.online, false);
  assert.equal(detail?.link, null, "other errors and rows get no link");
  screen.visible(false);
  assert.equal(stand.watching(), 0);
  screen.stop();
});
