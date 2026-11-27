// Draws the Requests tab of the Logs screen (S-21.21 to S-21.23) as the
// approved sketch sketches/logs.html lays it out: inside Workshop's panel
// only the one line; in a browser the status line (status, model loaded
// and context, queue, recording, "Clear finished"), its question in the
// page's own panel, the table (Started, Model with the first line of the
// prompt, Route, From, Status, Time, Tokens in → out, Speed), an opened
// row's error with "Open its log" (decision 538), prompt, reply, cut notes
// and numbers, and the privacy note. Every value, prompts and replies
// above all, is set as text, never as markup. Drawn again only when the
// view changed; an open prompt or reply keeps its scroll.

import { element } from "../../core/frame.ts";
import type { DetailView, RequestsView, RowView } from "./requests.ts";

export type { DetailView, RequestsView, RowView };

/** What the owner can do. */
export interface RequestsAct {
  open(id: string): void;
  askClear(): void;
  cancelClear(): void;
  clear(): void;
  openLog(id: string): void;
}

type Shown = Extract<RequestsView, { kind: "shown" }>;

/** The note under the table (the sketch's). */
const PRIVACY =
  "The newest 50 chats sent to the Gateway (Workshop's and other programs', local and online models), kept in memory only and emptied when the Gateway restarts. Only this page, opened in a browser from the tray, can read them. Prompts are kept as text: pictures show as [image], and keys and headers are never kept.";

/** The table's headings; the last three are numbers. */
const HEADINGS = ["Started", "Model", "Route", "From", "Status", "Time", "Tokens in → out", "Speed"];

/** A button of `className` with `text` doing `run`. */
function button(className: string, text: string, run: () => void): HTMLButtonElement {
  const made = element("button", className, text);
  made.type = "button";
  made.addEventListener("click", (event) => {
    event.stopPropagation();
    run();
  });
  return made;
}

/** `label` then `value` in bold, as the sketch's status line writes them. */
function labelled(className: string, ...parts: (string | { bold: string })[]): HTMLElement {
  const made = element("span", className);
  made.append(...parts.map((part) => (typeof part === "string" ? document.createTextNode(part) : element("b", "", part.bold))));
  return made;
}

/** The status line. */
function statusLine(view: Shown, act: RequestsAct): HTMLElement {
  const line = element("div", "rv-req-stat");
  line.append(element("span", view.status.tone === "" ? "rv-req-pill" : `rv-req-pill rv-${view.status.tone}`, view.status.words));
  line.append(
    view.model === null
      ? element("span", "rv-req-model", "No model loaded")
      : labelled("rv-req-model", "Model loaded: ", { bold: view.model }, ...(view.context === null ? [] : [` · context ${view.context}`])),
  );
  if (view.queue !== null) {
    line.append(
      labelled("rv-req-queue", "Queue: ", { bold: String(view.queue.running) }, " running, ", { bold: String(view.queue.waiting) }, " waiting, ", { bold: String(view.queue.free) }, " free"),
    );
  }
  if (view.recording) {
    line.append(labelled("rv-req-recording", "Recording: ", { bold: "on" }));
  } else {
    const off = element("span", "rv-req-recording");
    off.append(element("span", "rv-req-pill rv-warn", "Recording is off"), " new chats are not recorded (Settings > Gateway)");
    line.append(off);
  }
  const right = element("span", "rv-req-right");
  right.append(button("rv-req-clear", "Clear finished", () => act.askClear()));
  line.append(right);
  return line;
}

/** "Clear finished"'s question. */
function question(words: string, act: RequestsAct): HTMLElement {
  const box = element("div", "rv-req-confirm");
  box.setAttribute("role", "alertdialog");
  const buttons = element("div", "rv-req-btns");
  buttons.append(button("rv-req-yes", "Clear", () => act.clear()), button("rv-req-no", "Cancel", () => act.cancelClear()));
  box.append(element("span", "rv-req-question", words), buttons);
  return box;
}

/** A cell of `className` with `text`. */
function cell(className: string, text: string): HTMLTableCellElement {
  return element("td", className, text);
}

/** An opened row's details. */
function details(row: RowView, detail: DetailView, act: RequestsAct): HTMLElement {
  const box = element("div", "rv-req-detail");
  if (detail.error !== null) {
    const error = element("div", "rv-req-err");
    error.append(element("span", "rv-req-err-text", detail.error));
    if (detail.link !== null) {
      error.append(" ", button("rv-req-log", detail.link, () => act.openLog(row.id)));
    }
    box.append(error);
  }
  box.append(element("h4", "rv-req-h", "Prompt"), element("pre", "rv-req-prompt", detail.prompt));
  if (detail.promptLetGo) {
    box.append(element("div", "rv-req-cut", "Only the first 360 characters were kept: the full prompt was let go to make room for newer ones."));
  }
  const replyHead = element("h4", "rv-req-h", "Reply");
  if (detail.writing) {
    replyHead.append(" ", element("span", "rv-req-pill rv-acc rv-req-writing", "still writing"));
  }
  box.append(replyHead);
  if (detail.noReply) {
    box.append(element("pre", "rv-req-reply rv-req-none", "(no reply)"));
  } else {
    box.append(element("pre", "rv-req-reply", detail.writing ? `${detail.reply} ▍` : detail.reply));
  }
  if (detail.replyCut) {
    box.append(element("div", "rv-req-cut", "The reply passed 12,000 characters; only the first 12,000 were kept."));
  }
  const kv = element("div", "rv-req-kv");
  for (const [label, value] of detail.numbers) {
    const pair = element("div", "");
    pair.append(element("span", "", label), element("b", "", value));
    kv.append(pair);
  }
  box.append(element("h4", "rv-req-h", "Numbers"), kv);
  if (detail.online) {
    box.append(element("div", "rv-req-online", "An online model: its provider gives no speeds, so they show as —."));
  }
  return box;
}

/** A row, and its details when open. */
function rows(row: RowView, act: RequestsAct): HTMLTableRowElement[] {
  const line = element("tr", row.open ? "rv-req-row rv-open" : "rv-req-row");
  line.tabIndex = 0;
  line.setAttribute("aria-expanded", String(row.open));
  line.addEventListener("click", () => act.open(row.id));
  line.addEventListener("keydown", (event) => {
    if (event.key === "Enter" || event.key === " ") {
      event.preventDefault();
      act.open(row.id);
    }
  });
  const model = cell("rv-req-m", row.model);
  model.append(element("span", "rv-req-prev", row.preview));
  const status = element("td", "");
  status.append(element("span", `rv-req-st rv-${row.status}`, row.statusWords));
  line.append(cell("rv-req-num rv-req-left", row.started), model, cell("rv-req-r", row.route), cell("", row.from), status, cell("rv-req-num", row.time), cell("rv-req-num", row.tokens), cell("rv-req-num", row.speed));
  if (!row.open) {
    return [line];
  }
  const more = element("tr", "rv-req-detail-row");
  const wide = element("td", "rv-req-wide");
  wide.colSpan = HEADINGS.length;
  wide.append(row.detail === null ? element("div", "rv-req-detail rv-req-reading", "Reading…") : details(row, row.detail, act));
  more.append(wide);
  return [line, more];
}

/** The table. */
function table(view: Shown, act: RequestsAct): HTMLElement {
  const box = element("div", "rv-req-box");
  const made = element("table", "rv-req-table");
  const head = element("tr", "");
  HEADINGS.forEach((words, index) => head.append(element("th", index >= 5 ? "rv-req-num" : "", words)));
  made.append(head);
  if (view.empty !== null) {
    const empty = element("tr", "");
    const wide = element("td", "");
    wide.colSpan = HEADINGS.length;
    wide.append(element("div", "rv-req-empty", view.empty));
    empty.append(wide);
    made.append(empty);
  } else if (!view.known) {
    const waiting = element("tr", "");
    const wide = element("td", "");
    wide.colSpan = HEADINGS.length;
    wide.append(element("div", "rv-req-empty", "Reading the requests…"));
    waiting.append(wide);
    made.append(waiting);
  }
  for (const row of view.rows) {
    made.append(...rows(row, act));
  }
  box.append(made);
  return box;
}

/** Draws into `host`; gives what shows each view. */
export function requestsView(host: HTMLElement, act: RequestsAct): (view: RequestsView) => void {
  let drawn = "";
  return (view) => {
    const key = JSON.stringify(view);
    if (key === drawn) {
      return;
    }
    drawn = key;
    if (view.kind === "panel") {
      host.replaceChildren(element("div", "rv-logs-panel-only", view.line));
      return;
    }
    const kept = ["rv-req-prompt", "rv-req-reply"].map((name) => host.querySelector(`.${name}`)?.scrollTop ?? 0);
    const parts: HTMLElement[] = [statusLine(view, act)];
    if (view.question !== null) {
      parts.push(question(view.question, act));
    }
    parts.push(table(view, act), element("p", "rv-req-privacy", PRIVACY));
    host.replaceChildren(...parts);
    ["rv-req-prompt", "rv-req-reply"].forEach((name, index) => {
      const box = host.querySelector(`.${name}`);
      if (box !== null) {
        box.scrollTop = kept[index] ?? 0;
      }
    });
  };
}
