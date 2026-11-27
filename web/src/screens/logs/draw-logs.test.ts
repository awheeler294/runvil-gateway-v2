// The Logs screen as drawn (draw-logs.ts; S-20.36, the approved sketch
// sketches/logs.html): inside Workshop's panel only the one line; in a
// browser the list in its two groups with the chosen log lit, the folder,
// the path, numbered lines coloured by kind with `<redacted>` as its chip
// (every value set as text, never markup), the dividers, the "Earlier
// lines" note, an empty log's words, Follow and Export logs with their
// states, the export's note, and the footer. New lines while following are
// added below the ones drawn, which stay. In jsdom, a test-only document
// for Node (OVERNIGHT-DECISIONS.md entry 66). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { type Act, logsView } from "./draw-logs.ts";

/** What the drawing is given. */
type LogsView = Parameters<ReturnType<typeof logsView>>[0];

type Shown = Extract<LogsView, { kind: "shown" }>;

const VIEW: Shown = {
  kind: "shown",
  groups: [
    {
      heading: "Model servers (newest first)",
      sources: [
        { id: "llama-server:aa", label: "llama-q-52011.log", meta: "180 KB · 14:22", running: "running", on: true },
        { id: "llama-server:bb", label: "<b>llama-g.log</b>", meta: "40 KB · Yesterday 18:40", running: null, on: false },
      ],
    },
    { heading: "The Gateway (this run, then earlier runs)", sources: [{ id: "gateway:cc", label: "gateway.log", meta: "empty · 14:22", running: "this run", on: false }] },
  ],
  dir: "C:\\Users\\me\\.runvil\\logs",
  path: "C:\\Users\\me\\.runvil\\logs\\llama-q-52011.log",
  status: "ok",
  message: null,
  lines: [
    { n: 1, text: "# llama-server.exe --api-key <redacted>", kind: "cmd", marked: false },
    { n: 2, text: "<img src=x> failed: out of memory", kind: "err", marked: false },
    { n: 3, text: "main: listening", kind: "", marked: false },
  ],
  dividers: [{ before: 3, text: "This log started again here." }],
  earlier: "Earlier lines are not shown: this is the end of the log (its last 3 lines). Export logs saves more.",
  follow: false,
  following: false,
  footer: "Follow is off: this is the log as it was when you opened it.",
  exporting: false,
  exportNote: null,
  bottom: 1,
};

/** The view drawn in a fresh document; what was asked. */
function drawn(view: LogsView) {
  const dom = new JSDOM("<!doctype html><html><body></body></html>");
  (globalThis as { document?: Document }).document = dom.window.document as unknown as Document;
  const host = dom.window.document.body as unknown as HTMLElement;
  const asked: string[] = [];
  const act: Act = {
    choose: (id) => asked.push(`choose ${id}`),
    follow: () => asked.push("follow"),
    exportLogs: () => asked.push("export"),
    closeExportNote: () => asked.push("close"),
  };
  const update = logsView(host, act);
  update(view);
  return { host, asked, update };
}

const texts = (host: HTMLElement, selector: string): string[] =>
  Array.from(host.querySelectorAll(selector)).map((one) => one.textContent ?? "");

test("s20_36_inside_workshops_panel_only_the_one_line", () => {
  const { host } = drawn({ kind: "panel", line: "Open it in a browser." });
  assert.deepEqual(texts(host, ".rv-logs-panel-only"), ["Open it in a browser."]);
  assert.equal(host.querySelector(".rv-logs-wrap"), null);
  assert.equal(host.querySelector("button"), null);
});

test("s20_36_the_list_the_chosen_log_and_its_lines_as_the_sketch_draws_them", () => {
  const { host, asked } = drawn(VIEW);
  assert.deepEqual(texts(host, ".rv-logs-src-h"), ["Model servers (newest first)", "The Gateway (this run, then earlier runs)"]);
  assert.deepEqual(texts(host, ".rv-logs-src .rv-logs-nm"), ["llama-q-52011.log", "<b>llama-g.log</b>", "gateway.log"]);
  assert.equal(host.querySelector(".rv-logs-src b"), null, "a name is text, never markup");
  assert.deepEqual(texts(host, ".rv-logs-src .rv-logs-meta"), ["180 KB · 14:22 · running", "40 KB · Yesterday 18:40", "empty · 14:22 · this run"]);
  assert.deepEqual(texts(host, ".rv-logs-src.rv-on .rv-logs-nm"), ["llama-q-52011.log"]);
  assert.equal(host.querySelector(".rv-logs-src.rv-on")?.getAttribute("aria-pressed"), "true");
  assert.deepEqual(texts(host, ".rv-logs-folder"), ["Folder: C:\\Users\\me\\.runvil\\logs"]);
  assert.deepEqual(texts(host, ".rv-logs-path"), [VIEW.path ?? ""]);
  // The lines: numbered, coloured, `<redacted>` as its chip, markup as text.
  const rows = Array.from(host.querySelectorAll(".rv-logs-lines > *"));
  assert.deepEqual(
    rows.map((row) => [row.className, row.textContent]),
    [
      ["rv-logs-ln rv-logs-cmd", "1# llama-server.exe --api-key <redacted>"],
      ["rv-logs-ln rv-logs-err", "2<img src=x> failed: out of memory"],
      ["rv-logs-divider", "This log started again here."],
      ["rv-logs-ln", "3main: listening"],
    ],
  );
  assert.equal(host.querySelector(".rv-logs-lines img"), null);
  assert.deepEqual(texts(host, ".rv-logs-lines .rv-logs-red"), ["<redacted>"]);
  assert.deepEqual(texts(host, ".rv-logs-earlier"), [VIEW.earlier ?? ""]);
  // Follow, Export logs and the footer.
  const follow = host.querySelector<HTMLButtonElement>(".rv-logs-switch");
  assert.equal(follow?.textContent, "Follow");
  assert.equal(follow?.getAttribute("aria-pressed"), "false");
  const exporting = host.querySelector<HTMLButtonElement>(".rv-logs-export");
  assert.equal(exporting?.textContent, "Export logs");
  assert.equal(exporting?.disabled, false);
  assert.deepEqual(texts(host, ".rv-logs-foot-text"), [VIEW.footer]);
  assert.deepEqual(texts(host, ".rv-logs-foot-keys"), ["Keys are hidden by the Gateway: <redacted>"]);
  host.querySelectorAll<HTMLButtonElement>(".rv-logs-src")[2]?.click();
  follow?.click();
  exporting?.click();
  assert.deepEqual(asked, ["choose gateway:cc", "follow", "export"]);
});

test("s20_36_s21_9_an_empty_log_waiting_and_the_follow_and_export_states", () => {
  const { host, update, asked } = drawn({ ...VIEW, status: "empty", message: "This log is empty.", lines: [], dividers: [], earlier: null });
  assert.deepEqual(texts(host, ".rv-logs-empty"), ["This log is empty."]);
  assert.equal(host.querySelector(".rv-logs-earlier"), null);
  update({ ...VIEW, status: "waiting", lines: [], dividers: [], earlier: null });
  assert.deepEqual(texts(host, ".rv-logs-empty"), ["Reading the log…"]);
  update({
    ...VIEW,
    follow: true,
    following: true,
    footer: "Following: new lines appear as they are written.",
    exporting: true,
    exportNote: null,
  });
  assert.equal(host.querySelector(".rv-logs-switch")?.getAttribute("aria-pressed"), "true");
  assert.ok(host.querySelector(".rv-logs-switch")?.classList.contains("rv-on"));
  assert.ok(host.querySelector(".rv-logs-foot .rv-logs-spin") !== null);
  const button = host.querySelector<HTMLButtonElement>(".rv-logs-export");
  assert.equal(button?.textContent, "Preparing the ZIP…");
  assert.equal(button?.disabled, true);
  update({ ...VIEW, exportNote: { ok: false, text: "A log export is already running. Wait for it to finish and try again." } });
  assert.deepEqual(texts(host, ".rv-logs-notice.rv-err .rv-logs-notice-text"), ["A log export is already running. Wait for it to finish and try again."]);
  host.querySelector<HTMLButtonElement>(".rv-logs-notice button")?.click();
  update({ ...VIEW, exportNote: { ok: true, text: "Saved a.zip (3 logs) to your Downloads folder." } });
  assert.equal(host.querySelectorAll(".rv-logs-notice.rv-ok").length, 1);
  assert.deepEqual(asked, ["close"]);
});

test("s20_36_new_lines_while_following_are_added_below_the_ones_drawn", () => {
  const { host, update } = drawn({ ...VIEW, earlier: null, dividers: [] });
  const first = host.querySelector(".rv-logs-ln");
  update({
    ...VIEW,
    earlier: null,
    follow: true,
    lines: [...VIEW.lines, { n: 4, text: "slot release", kind: "", marked: false }],
    dividers: [{ before: 4, text: "Some lines were skipped" }],
  });
  assert.equal(host.querySelector(".rv-logs-ln"), first, "the lines drawn stay");
  assert.deepEqual(texts(host, ".rv-logs-lines > *").slice(-2), ["Some lines were skipped", "4slot release"]);
  assert.ok(host.querySelector(".rv-logs-lines > :last-child")?.classList.contains("rv-logs-new"));
  // Another log: drawn afresh.
  update({ ...VIEW, earlier: null, dividers: [], bottom: 2, lines: [{ n: 1, text: "other", kind: "", marked: false }] });
  assert.deepEqual(texts(host, ".rv-logs-lines > *"), ["1other"]);
});

test("s20_36_the_lines_an_error_quotes_are_marked_red", () => {
  const { host } = drawn({ ...VIEW, lines: [VIEW.lines[0], { n: 2, text: "cudaMalloc failed", kind: "err" as const, marked: true }].filter((line) => line !== undefined) });
  const rows = Array.from(host.querySelectorAll(".rv-logs-ln"));
  assert.deepEqual(
    rows.map((row) => row.className),
    ["rv-logs-ln rv-logs-cmd", "rv-logs-ln rv-logs-err rv-logs-hl"],
  );
});
