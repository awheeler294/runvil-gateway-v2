// The Requests tab as drawn (draw-requests.ts; S-21.21 to S-21.23, the
// approved sketch sketches/logs.html, decision 538): the status line, the
// table with the first line of each prompt, an opened row with its prompt
// and reply as text (never markup), "Open its log", "Clear finished"'s
// question, the empty list and the panel's one line. In jsdom, a test-only
// document for Node (OVERNIGHT-DECISIONS.md entry 66). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { type DetailView, type RequestsAct, type RequestsView, type RowView, requestsView } from "./draw-requests.ts";

type Shown = Extract<RequestsView, { kind: "shown" }>;

const DETAIL: DetailView = {
  error: "gemma could not load",
  link: "Open its log",
  prompt: "user: <img src=x onerror=alert(1)>",
  promptLetGo: true,
  reply: "",
  noReply: true,
  writing: false,
  replyCut: true,
  numbers: [
    ["Status", "Failed"],
    ["Monitor id", "mon-a"],
  ],
  online: true,
};

const ROW: RowView = {
  id: "mon-a",
  started: "14:21:10",
  model: "qwen",
  preview: "user: What is <b>bold</b>?",
  route: "/v1/chat/completions",
  from: "A program with the key",
  status: "error",
  statusWords: "Failed",
  time: "6.3 s",
  tokens: "—",
  speed: "—",
  open: true,
  detail: DETAIL,
};

const VIEW: Shown = {
  kind: "shown",
  known: true,
  count: 2,
  status: { words: "Generating", tone: "acc" },
  model: "qwen",
  context: "32,768",
  queue: { running: 1, waiting: 0, free: 3 },
  recording: true,
  question: null,
  rows: [ROW, { ...ROW, id: "mon-b", status: "running", statusWords: "Running", open: false, detail: null }],
  empty: null,
};

function drawn(view: RequestsView) {
  const dom = new JSDOM("<!doctype html><html><body></body></html>");
  (globalThis as { document?: Document }).document = dom.window.document as unknown as Document;
  const host = dom.window.document.body as unknown as HTMLElement;
  const asked: string[] = [];
  const act: RequestsAct = {
    open: (id) => asked.push(`open ${id}`),
    askClear: () => asked.push("ask"),
    cancelClear: () => asked.push("cancel"),
    clear: () => asked.push("clear"),
    openLog: (id) => asked.push(`log ${id}`),
  };
  const update = requestsView(host, act);
  update(view);
  return { host, asked, update };
}

const texts = (host: HTMLElement, selector: string): string[] => Array.from(host.querySelectorAll(selector)).map((one) => one.textContent ?? "");

test("s20_36_s21_2_inside_workshops_panel_only_the_one_line", () => {
  const { host } = drawn({ kind: "panel", line: "Open it in a browser." });
  assert.deepEqual(texts(host, ".rv-logs-panel-only"), ["Open it in a browser."]);
  assert.equal(host.querySelector("button"), null);
});

test("s21_21_the_status_line_and_the_table_as_the_sketch_draws_them", () => {
  const { host, asked } = drawn(VIEW);
  assert.deepEqual(texts(host, ".rv-req-stat .rv-req-pill"), ["Generating"]);
  assert.deepEqual(texts(host, ".rv-req-model"), ["Model loaded: qwen · context 32,768"]);
  assert.deepEqual(texts(host, ".rv-req-queue"), ["Queue: 1 running, 0 waiting, 3 free"]);
  assert.deepEqual(texts(host, ".rv-req-recording"), ["Recording: on"]);
  assert.deepEqual(texts(host, ".rv-req-table th"), ["Started", "Model", "Route", "From", "Status", "Time", "Tokens in → out", "Speed"]);
  const row = host.querySelector(".rv-req-row");
  assert.deepEqual(
    Array.from(row?.querySelectorAll("td") ?? []).map((cell) => cell.textContent),
    ["14:21:10", "qwenuser: What is <b>bold</b>?", "/v1/chat/completions", "A program with the key", "Failed", "6.3 s", "—", "—"],
  );
  assert.equal(host.querySelector(".rv-req-row b"), null, "the prompt's line is text, never markup");
  (host.querySelectorAll(".rv-req-row")[1] as HTMLElement).click();
  (host.querySelector(".rv-req-clear") as HTMLElement).click();
  assert.deepEqual(asked, ["open mon-b", "ask"]);
});

test("s21_22_an_opened_row_shows_its_prompt_and_reply_as_text_and_its_link", () => {
  const { host, asked } = drawn(VIEW);
  assert.deepEqual(texts(host, ".rv-req-err-text"), ["gemma could not load"]);
  assert.deepEqual(texts(host, ".rv-req-prompt"), ["user: <img src=x onerror=alert(1)>"]);
  assert.equal(host.querySelector(".rv-req-detail img"), null, "no markup from a prompt");
  assert.deepEqual(texts(host, ".rv-req-cut"), [
    "Only the first 360 characters were kept: the full prompt was let go to make room for newer ones.",
    "The reply passed 12,000 characters; only the first 12,000 were kept.",
  ]);
  assert.deepEqual(texts(host, ".rv-req-reply"), ["(no reply)"]);
  assert.deepEqual(texts(host, ".rv-req-kv span"), ["Status", "Monitor id"]);
  assert.deepEqual(texts(host, ".rv-req-online"), ["An online model: its provider gives no speeds, so they show as —."]);
  (host.querySelector(".rv-req-log") as HTMLElement).click();
  assert.deepEqual(asked, ["log mon-a"]);
});

test("s21_22_a_running_row_says_still_writing", () => {
  const { host } = drawn({ ...VIEW, rows: [{ ...ROW, status: "running", detail: { ...DETAIL, error: null, link: null, noReply: false, reply: "Amber and", writing: true, promptLetGo: false, replyCut: false, online: false } }] });
  assert.deepEqual(texts(host, ".rv-req-writing"), ["still writing"]);
  assert.deepEqual(texts(host, ".rv-req-reply"), ["Amber and ▍"]);
  assert.equal(host.querySelector(".rv-req-err"), null);
});

test("s21_23_clear_finished_asks_first_and_an_empty_list_says_so", () => {
  const { host, asked } = drawn({ ...VIEW, question: "Clear the 1 finished request?", rows: [], empty: "No requests recorded yet.", recording: false, model: null, queue: null, status: { words: "Idle", tone: "" } });
  assert.deepEqual(texts(host, ".rv-req-question"), ["Clear the 1 finished request?"]);
  assert.deepEqual(texts(host, ".rv-req-empty"), ["No requests recorded yet."]);
  assert.deepEqual(texts(host, ".rv-req-model"), ["No model loaded"]);
  assert.deepEqual(texts(host, ".rv-req-queue"), []);
  assert.deepEqual(texts(host, ".rv-req-recording"), ["Recording is off new chats are not recorded (Settings > Gateway)"]);
  (host.querySelector(".rv-req-no") as HTMLElement).click();
  (host.querySelector(".rv-req-yes") as HTMLElement).click();
  assert.deepEqual(asked, ["cancel", "clear"]);
});
