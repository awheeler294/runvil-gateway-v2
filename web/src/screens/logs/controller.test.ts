// The Logs screen's controller (controller.ts; S-20.36, S-21.5 to S-21.10,
// decisions 538, 575, 578): inside Workshop's panel only the one line and no
// call; in a browser the list grouped as the sketch has it, the default log
// read, another log chosen, Follow adding only new lines every 2 seconds
// with a divider when the log started again or lines were skipped, the
// lines kept to the newest 5,000, Export saving the Gateway's ZIP or showing
// its message, and closing stopping every timer. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { FOLLOW_MS, type LogsDeps, type LogsView, MAX_LINES, PANEL_LINE, openLogs } from "./controller.ts";

/** What Export logs gives. */
type FileAnswer = Awaited<ReturnType<LogsDeps["exportLogs"]>>;

const DIR = "C:\\Users\\me\\.runvil\\logs";
const NOW = new Date(2026, 10, 27, 14, 30);
const AT = Math.floor(new Date(2026, 10, 27, 14, 22).getTime() / 1000);

const LLAMA = { id: "llama-server:aa", family: "llama-server", label: "llama-q-52011.log", path: `${DIR}\\llama-q-52011.log`, size_bytes: 184320, modified_at: AT, is_current: true };
const OLD = { ...LLAMA, id: "llama-server:bb", label: "llama-g-52013.log", path: `${DIR}\\llama-g-52013.log`, size_bytes: 41210, is_current: false };
const GATEWAY = { id: "gateway:cc", family: "gateway", label: "gateway.log", path: `${DIR}\\gateway.log`, size_bytes: 0, modified_at: AT, is_current: true };
const LIST = { sources: [LLAMA, OLD, GATEWAY], default_source_id: LLAMA.id, log_dir: DIR };

function read(lines: string[], extra: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    status: "ok",
    reason: null,
    source_id: LLAMA.id,
    path: LLAMA.path,
    lines,
    cursor: `c1.${lines.length}`,
    reset: true,
    reset_reason: "initial",
    dropped_bytes: 0,
    truncated_head: false,
    more_pending: false,
    size_bytes: 10,
    ...extra,
  };
}

/** A test's stand-ins: answers by address, the timers it started, what was saved. */
function standIns(answers: Map<string, unknown>) {
  const asked: string[] = [];
  const timers: { ms: number; task: () => Promise<void>; stopped: boolean }[] = [];
  const saved: string[] = [];
  let exported: FileAnswer | undefined = { file: new Blob(["PK"]), name: "runvil-gateway-logs-20261127-132245.zip" };
  const deps: LogsDeps = {
    sources: () => {
      asked.push("/admin/logs/sources");
      return Promise.resolve(LIST);
    },
    read: (address) => {
      asked.push(address);
      return Promise.resolve(answers.get(address));
    },
    exportLogs: () => {
      asked.push("/admin/logs/export");
      return Promise.resolve(exported);
    },
    save: (_file, name) => saved.push(name),
    every: (ms, task) => {
      const timer = { ms, task, stopped: false };
      timers.push(timer);
      void task();
      return () => {
        timer.stopped = true;
      };
    },
    now: () => NOW,
  };
  return {
    deps,
    asked,
    timers,
    saved,
    setExport: (answer: FileAnswer | undefined) => {
      exported = answer;
    },
  };
}

/** Lets the promises in flight settle. */
const settle = () => new Promise((done) => setTimeout(done, 0));

type Shown = Extract<LogsView, { kind: "shown" }>;

function last(views: LogsView[]): Shown {
  const view = views[views.length - 1];
  assert.ok(view !== undefined && view.kind === "shown", JSON.stringify(view));
  return view;
}

test("s20_36_s20_4_inside_workshops_panel_only_the_one_line_and_no_call", async () => {
  const stand = standIns(new Map());
  const views: LogsView[] = [];
  const screen = openLogs("panel", stand.deps, (view) => views.push(view));
  await settle();
  assert.deepEqual(views, [{ kind: "panel", line: PANEL_LINE }]);
  assert.equal(PANEL_LINE, "Logs and requests can only be read with the page opened in a browser: open Settings from the tray.");
  assert.deepEqual(stand.asked, []);
  screen.follow();
  await screen.exportLogs();
  assert.deepEqual(stand.asked, []);
  assert.equal(stand.timers.length, 0);
});

test("s20_36_s21_5_s21_6_the_list_grouped_and_the_default_log_read", async () => {
  const answers = new Map<string, unknown>([
    ["/admin/logs?source=llama-server%3Aaa", read(["# llama-server.exe --port 52011 --api-key <redacted>", "cudaMalloc failed: out of memory", "main: listening"], { truncated_head: true })],
  ]);
  const stand = standIns(answers);
  const views: LogsView[] = [];
  openLogs("browser", stand.deps, (view) => views.push(view));
  await settle();
  const view = last(views);
  assert.deepEqual(
    view.groups.map((group) => [group.heading, group.sources.map((source) => [source.label, source.meta, source.running, source.on])]),
    [
      [
        "Model servers (newest first)",
        [
          ["llama-q-52011.log", "180 KB · 14:22", "running", true],
          ["llama-g-52013.log", "40 KB · 14:22", null, false],
        ],
      ],
      ["The Gateway (this run, then earlier runs)", [["gateway.log", "empty · 14:22", "this run", false]]],
    ],
  );
  assert.equal(view.dir, DIR);
  assert.equal(view.path, LLAMA.path);
  assert.equal(view.status, "ok");
  assert.deepEqual(
    view.lines.map((line) => [line.n, line.kind, line.text]),
    [
      [1, "cmd", "# llama-server.exe --port 52011 --api-key <redacted>"],
      [2, "err", "cudaMalloc failed: out of memory"],
      [3, "", "main: listening"],
    ],
  );
  assert.equal(view.earlier, "Earlier lines are not shown: this is the end of the log (its last 3 lines). Export logs saves more.");
  assert.equal(view.follow, false);
  assert.equal(view.footer, "Follow is off: this is the log as it was when you opened it.");
  assert.equal(view.exporting, false);
  assert.deepEqual(stand.asked, ["/admin/logs/sources", "/admin/logs?source=llama-server%3Aaa"]);
});

test("s20_36_s21_9_another_log_chosen_an_empty_one_and_one_that_cannot_be_read", async () => {
  const answers = new Map<string, unknown>([
    ["/admin/logs?source=llama-server%3Aaa", read(["one"])],
    ["/admin/logs?source=gateway%3Acc", read([], { status: "empty", cursor: null })],
    ["/admin/logs?source=llama-server%3Abb", read([], { status: "unreadable", reason: "The file is in use (<redacted>)." })],
  ]);
  const stand = standIns(answers);
  const views: LogsView[] = [];
  const screen = openLogs("browser", stand.deps, (view) => views.push(view));
  await settle();
  const bottom = last(views).bottom;
  screen.choose("gateway:cc");
  await settle();
  let view = last(views);
  assert.equal(view.status, "empty");
  assert.equal(view.message, "This log is empty.");
  assert.deepEqual(view.lines, []);
  assert.ok(view.bottom > bottom, "a chosen log opens at its end");
  assert.equal(view.groups[1]?.sources[0]?.on, true);
  screen.choose("llama-server:bb");
  await settle();
  view = last(views);
  assert.equal(view.status, "unreadable");
  assert.equal(view.message, "The file is in use (<redacted>).");
  // The list is read again with each choice.
  assert.equal(stand.asked.filter((address) => address === "/admin/logs/sources").length, 3);
});

test("s20_36_s21_7_decision_578_follow_adds_only_new_lines_with_dividers", async () => {
  const first = "/admin/logs?source=llama-server%3Aaa";
  const answers = new Map<string, unknown>([
    [first, read(["a", "b"])],
    [`${first}&cursor=c1.2`, read(["c"], { reset: false, reset_reason: null, cursor: "c1.3" })],
    [`${first}&cursor=c1.3`, read(["d"], { reset: false, reset_reason: null, dropped_bytes: 900, cursor: "c1.4" })],
    [`${first}&cursor=c1.4`, read(["fresh"], { reset: true, reset_reason: "truncated", cursor: "c1.5" })],
  ]);
  const stand = standIns(answers);
  const views: LogsView[] = [];
  const screen = openLogs("browser", stand.deps, (view) => views.push(view));
  await settle();
  screen.follow();
  await settle();
  assert.equal(stand.timers.length, 1);
  assert.equal(stand.timers[0]?.ms, FOLLOW_MS);
  assert.equal(FOLLOW_MS, 2000);
  let view = last(views);
  assert.equal(view.follow, true);
  assert.equal(view.following, true);
  assert.equal(view.footer, "Following: new lines appear as they are written.");
  assert.deepEqual(view.lines.map((line) => line.text), ["a", "b", "c"]);
  await stand.timers[0]?.task();
  await stand.timers[0]?.task();
  view = last(views);
  assert.deepEqual(view.lines.map((line) => [line.n, line.text]), [[1, "a"], [2, "b"], [3, "c"], [4, "d"], [5, "fresh"]]);
  assert.deepEqual(view.dividers, [
    { before: 4, text: "Some lines were skipped" },
    { before: 5, text: "This log started again here." },
  ]);
  // Follow off: the timer stops.
  screen.follow();
  assert.equal(stand.timers[0]?.stopped, true);
  assert.equal(last(views).follow, false);
});

test("s20_36_following_a_log_nothing_writes_says_so_and_choosing_restarts_the_follow", async () => {
  const answers = new Map<string, unknown>([
    ["/admin/logs?source=llama-server%3Aaa", read(["a"])],
    ["/admin/logs?source=llama-server%3Abb", read(["old"])],
  ]);
  const stand = standIns(answers);
  const views: LogsView[] = [];
  const screen = openLogs("browser", stand.deps, (view) => views.push(view));
  await settle();
  screen.follow();
  screen.choose("llama-server:bb");
  await settle();
  const view = last(views);
  assert.equal(view.follow, true);
  assert.equal(view.following, false);
  assert.equal(view.footer, "Following, but nothing writes to this log any more.");
  assert.equal(stand.timers[0]?.stopped, true);
  assert.equal(stand.timers.length, 2);
  screen.stop();
  assert.ok(stand.timers.every((timer) => timer.stopped), "closing leaves no timer");
});

test("s20_36_the_lines_kept_are_the_newest_5000", async () => {
  const many = Array.from({ length: 4999 }, (_, index) => `line ${index + 1}`);
  const first = "/admin/logs?source=llama-server%3Aaa";
  const answers = new Map<string, unknown>([
    [first, read(many)],
    [`${first}&cursor=c1.4999`, read(["x", "y", "z"], { reset: false, reset_reason: null, cursor: "c1.5002" })],
  ]);
  const stand = standIns(answers);
  const views: LogsView[] = [];
  const screen = openLogs("browser", stand.deps, (view) => views.push(view));
  await settle();
  assert.equal(last(views).earlier, null);
  screen.follow();
  await settle();
  const view = last(views);
  assert.equal(MAX_LINES, 5000);
  assert.equal(view.lines.length, 5000);
  assert.deepEqual(view.lines[0], { n: 3, text: "line 3", kind: "", marked: false });
  assert.equal(view.lines[4999]?.text, "z");
  assert.equal(view.earlier, "Earlier lines are not shown: this is the end of the log (its last 5,000 lines). Export logs saves more.");
});

test("s20_36_s21_10_decision_575_export_saves_the_zip_or_shows_the_gateways_message", async () => {
  const stand = standIns(new Map([["/admin/logs?source=llama-server%3Aaa", read(["a"])]]));
  const views: LogsView[] = [];
  const screen = openLogs("browser", stand.deps, (view) => views.push(view));
  await settle();
  const exporting = screen.exportLogs();
  assert.equal(last(views).exporting, true);
  await exporting;
  let view = last(views);
  assert.equal(view.exporting, false);
  assert.deepEqual(stand.saved, ["runvil-gateway-logs-20261127-132245.zip"]);
  assert.deepEqual(view.exportNote, { ok: true, text: "Saved runvil-gateway-logs-20261127-132245.zip (3 logs) to your Downloads folder." });
  screen.closeExportNote();
  assert.equal(last(views).exportNote, null);
  stand.setExport({ words: "A log export is already running. Wait for it to finish and try again." });
  await screen.exportLogs();
  view = last(views);
  assert.deepEqual(view.exportNote, { ok: false, text: "A log export is already running. Wait for it to finish and try again." });
  assert.equal(stand.saved.length, 1);
  // No name from the Gateway: a plain one of the page's own.
  stand.setExport({ file: new Blob(["PK"]), name: null });
  await screen.exportLogs();
  assert.equal(stand.saved[1], "runvil-gateway-logs.zip");
});

test("s20_36_s21_7_follow_turned_on_during_the_first_read_waits_for_it", async () => {
  const first = "/admin/logs?source=llama-server%3Aaa";
  const answers = new Map<string, unknown>([
    [first, read(["a"])],
    [`${first}&cursor=c1.1`, read(["b"], { reset: false, reset_reason: null, cursor: "c1.2" })],
  ]);
  const stand = standIns(answers);
  const views: LogsView[] = [];
  // The first read is held until the test lets it go.
  let letGo: () => void = () => undefined;
  const held = new Promise<void>((done) => {
    letGo = done;
  });
  const read0 = stand.deps.read;
  stand.deps.read = async (address) => {
    if (address === first) {
      await held;
    }
    return read0(address);
  };
  const screen = openLogs("browser", stand.deps, (view) => views.push(view));
  await settle();
  screen.follow();
  await settle();
  assert.equal(last(views).follow, true);
  assert.equal(stand.timers.length, 0, "no follow read before the first read is in");
  assert.ok(!stand.asked.includes("/admin/logs"), "never a read with no log and no cursor");
  letGo();
  await settle();
  await settle();
  assert.equal(stand.timers.length, 1);
  assert.deepEqual(stand.asked, ["/admin/logs/sources", first, `${first}&cursor=c1.1`]);
  assert.deepEqual(last(views).lines.map((line) => line.text), ["a", "b"]);
  screen.stop();
});

test("s20_36_a_link_from_an_error_chooses_that_models_log_with_the_quoted_lines_marked", async () => {
  const answers = new Map<string, unknown>([
    ["/admin/logs?source=llama-server%3Abb", read(["# llama-server.exe", "cudaMalloc failed: out of memory", "main: exiting due to model loading error"], { path: OLD.path })],
    ["/admin/logs?source=gateway%3Acc", read(["2026-11-27 14:02:11.204  INFO gateway: starting"], { path: GATEWAY.path })],
  ]);
  const stand = standIns(answers);
  const views: LogsView[] = [];
  const screen = openLogs("browser", stand.deps, (view) => views.push(view), { kind: "model", name: "g", quoted: ["cudaMalloc failed: out of memory", "main: exiting due to model loading error"] });
  await settle();
  let view = last(views);
  assert.equal(view.path, OLD.path, "the model's own log, not the default");
  assert.deepEqual(
    view.lines.map((line) => line.marked),
    [false, true, true],
  );
  assert.equal(view.groups[0]?.sources.find((one) => one.on)?.id, OLD.id);
  assert.ok(!stand.asked.includes("/admin/logs?source=llama-server%3Aaa"), "the default log is not read");
  // Follow on, then a link to the Gateway's log: Follow goes off, nothing marked.
  screen.follow();
  const bottom = view.bottom;
  screen.open({ kind: "gateway" });
  await settle();
  view = last(views);
  assert.equal(view.path, GATEWAY.path);
  assert.equal(view.follow, false);
  assert.deepEqual(view.lines.map((line) => line.marked), [false]);
  assert.ok(view.bottom > bottom, "the view goes to the marked lines, or the end, again");
  screen.stop();
});
