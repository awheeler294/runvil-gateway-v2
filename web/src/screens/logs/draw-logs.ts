// Draws the Logs screen's view (S-20.36) as the approved sketch
// sketches/logs.html lays it out: the title and its note; inside Workshop's
// panel only the one line; in a browser the export's note, then the list of
// logs on the left (two groups, the chosen log lit, the folder under them)
// and the chosen log on the right (its path, Follow, Export logs, the
// numbered lines, errors red, warnings amber, the command line blue, each
// `<redacted>` as the amber chip, the dividers, the footer). Every value is
// set as text, never as markup. While following, new lines are added below
// the ones drawn, and the view stays at the end when it was there.

import { element } from "../../core/frame.ts";
import { redactedParts } from "../../services/logs.ts";
import type { Divider, ListGroup, LogsView, ShownLine } from "./controller.ts";

/** What the owner can do. */
export interface Act {
  choose(id: string): void;
  follow(): void;
  exportLogs(): void;
  closeExportNote(): void;
}

type Shown = Extract<LogsView, { kind: "shown" }>;

/** The note under the title (the sketch's; the Requests tab adds its part in 17.7). */
const NOTE = "See what the Gateway and its model servers wrote, for example why a model failed to load.";

/** A button of `className` with `text` doing `run`. */
function button(className: string, text: string, run: () => void): HTMLButtonElement {
  const made = element("button", className, text);
  made.type = "button";
  made.addEventListener("click", run);
  return made;
}

/** The amber chip the Gateway's `<redacted>` shows as. */
function chip(): HTMLElement {
  return element("span", "rv-logs-red", "<redacted>");
}

/** `text` as text nodes, with each `<redacted>` as its chip. */
function withChips(text: string): Node[] {
  return redactedParts(text).map((part) => (part === null ? chip() : document.createTextNode(part)));
}

/** One line: its number, then its text. */
function lineRow(line: ShownLine, fresh: boolean): HTMLElement {
  const classes = ["rv-logs-ln"];
  if (line.kind !== "") {
    classes.push(`rv-logs-${line.kind}`);
  }
  if (fresh) {
    classes.push("rv-logs-new");
  }
  const row = element("div", classes.join(" "));
  const text = element("span", "rv-logs-text");
  text.append(...withChips(line.text));
  row.append(element("span", "rv-logs-no", String(line.n)), text);
  return row;
}

/** The rows for `lines`, each after the dividers that come before it. */
function rows(lines: readonly ShownLine[], dividers: readonly Divider[], fresh: boolean): HTMLElement[] {
  const made: HTMLElement[] = [];
  for (const line of lines) {
    for (const divider of dividers) {
      if (divider.before === line.n) {
        made.push(element("div", "rv-logs-divider", divider.text));
      }
    }
    made.push(lineRow(line, fresh));
  }
  return made;
}

/** The list of logs, in its groups. */
function sourceList(groups: readonly ListGroup[], act: Act): HTMLElement[] {
  const made: HTMLElement[] = [];
  for (const group of groups) {
    made.push(element("div", "rv-logs-src-h", group.heading));
    for (const one of group.sources) {
      const entry = button(one.on ? "rv-logs-src rv-on" : "rv-logs-src", "", () => act.choose(one.id));
      entry.setAttribute("aria-pressed", String(one.on));
      const meta = element("span", "rv-logs-meta", one.meta);
      if (one.running !== null) {
        meta.append(" · ", element("span", "rv-logs-run", one.running));
      }
      entry.append(element("span", "rv-logs-nm", one.label), meta);
      made.push(entry);
    }
  }
  return made;
}

/** Draws into `host`; gives what shows each view. */
export function logsView(host: HTMLElement, act: Act): (view: LogsView) => void {
  const wrap = element("div", "rv-logs");
  const top = element("div", "rv-logs-top");
  top.append(element("h1", "rv-logs-title", "Logs"), element("p", "rv-logs-note", NOTE));
  const body = element("div", "rv-logs-main");
  wrap.append(top, body);
  host.replaceChildren(wrap);

  const notice = element("div", "rv-logs-notice");
  const sources = element("div", "rv-logs-sources");
  const path = element("span", "rv-logs-path");
  const follow = button("rv-logs-switch", "", () => act.follow());
  const exporting = button("rv-logs-export", "", () => act.exportLogs());
  const head = element("div", "rv-logs-head");
  head.append(path, follow, exporting);
  const earlier = element("div", "rv-logs-earlier");
  const lines = element("div", "rv-logs-lines");
  const foot = element("div", "rv-logs-foot");
  const pane = element("div", "rv-logs-pane");
  pane.append(head, earlier, lines, foot);
  const split = element("div", "rv-logs-wrap");
  split.append(sources, pane);

  let panel = false;
  let drawnKey = "";
  let drawnFirst = 0;
  let drawnLast = 0;
  let drawnDividers = 0;
  let drawnList = "";

  /** The lines: added below when only new ones came, else drawn afresh. */
  const showLines = (view: Shown): void => {
    const key = `${view.bottom}|${view.path ?? ""}|${view.status}|${view.message ?? ""}`;
    const first = view.lines[0]?.n ?? 0;
    const lastLine = view.lines[view.lines.length - 1]?.n ?? 0;
    const atEnd = lines.scrollTop + lines.clientHeight >= lines.scrollHeight - 8;
    const oldDividers = view.dividers.filter((one) => one.before <= drawnLast).length;
    const appendOnly = key === drawnKey && first === drawnFirst && first !== 0 && oldDividers === drawnDividers && lastLine >= drawnLast;
    if (appendOnly) {
      lines.append(...rows(view.lines.filter((line) => line.n > drawnLast), view.dividers, true));
    } else if (view.lines.length === 0) {
      const words = view.status === "waiting" ? "Reading the log…" : (view.message ?? "This log is empty.");
      lines.replaceChildren(element("div", "rv-logs-empty", words));
    } else {
      lines.replaceChildren(...rows(view.lines, view.dividers, false));
    }
    const fresh = key !== drawnKey;
    drawnKey = key;
    drawnFirst = first;
    drawnLast = lastLine;
    drawnDividers = view.dividers.length;
    if (fresh || (view.follow && atEnd)) {
      lines.scrollTop = lines.scrollHeight;
    }
  };

  return (view) => {
    if (view.kind === "panel") {
      panel = true;
      body.replaceChildren(element("div", "rv-logs-panel-only", view.line));
      return;
    }
    if (panel || body.firstChild === null) {
      panel = false;
      body.replaceChildren(notice, split);
    }
    if (view.exportNote === null) {
      notice.hidden = true;
      notice.replaceChildren();
    } else {
      notice.hidden = false;
      notice.className = view.exportNote.ok ? "rv-logs-notice rv-ok" : "rv-logs-notice rv-err";
      notice.replaceChildren(element("span", "rv-logs-notice-text", view.exportNote.text), button("rv-logs-close", "✕", () => act.closeExportNote()));
      notice.lastElementChild?.setAttribute("aria-label", "Close");
    }
    const list = JSON.stringify([view.groups, view.dir]);
    if (list !== drawnList) {
      drawnList = list;
      const folder = element("div", "rv-logs-folder", "Folder: ");
      folder.append(element("span", "rv-logs-mono", view.dir));
      sources.replaceChildren(...sourceList(view.groups, act), folder);
    }
    path.textContent = view.path ?? "";
    follow.className = view.follow ? "rv-logs-switch rv-on" : "rv-logs-switch";
    follow.setAttribute("aria-pressed", String(view.follow));
    follow.replaceChildren(element("span", "rv-logs-track"), "Follow");
    exporting.disabled = view.exporting;
    exporting.replaceChildren(...(view.exporting ? [element("span", "rv-logs-spin"), "Preparing the ZIP…"] : ["Export logs"]));
    earlier.textContent = view.earlier ?? "";
    if (view.earlier === null) {
      earlier.remove();
    } else if (earlier.parentElement === null) {
      pane.insertBefore(earlier, lines);
    }
    showLines(view);
    const footText = element("span", "rv-logs-foot-text", view.footer);
    const keys = element("span", "rv-logs-foot-keys", "Keys are hidden by the Gateway: ");
    keys.append(chip());
    foot.replaceChildren(...(view.following ? [element("span", "rv-logs-spin"), footText, keys] : [footText, keys]));
  };
}
