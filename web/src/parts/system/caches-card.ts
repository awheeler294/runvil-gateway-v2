// The Caches card (S-20.33), as the owner's approved sketch draws it
// (sketches/models-on-computer.html): the title with the free space and
// Refresh; one row per cache with its tick box (only where it can be
// cleared), name, folders, entry count, reason or warning, size and, on a
// Hugging Face row, "Contents"; the total; Clear; the question in place
// under it; and what Clear did. Everything from the Gateway is set as text.

import { element } from "../../core/frame.ts";
import type { CachesView, ContentsView, Press, RowView } from "./caches-controller.ts";

/** What the card's controls do. */
export type Act = (press: Press) => void;

/**
 * A button with its class, words, action and `focus` name (the same control
 * in each drawing, so the keyboard's focus can be given back).
 */
function button(className: string, words: string, focus: string, act: () => void, disabled = false): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.disabled = disabled;
  made.dataset["focus"] = focus;
  made.addEventListener("click", act);
  return made;
}

/** A Hugging Face row's contents: each entry's name and size, then what is said. */
function contentsList(contents: ContentsView): HTMLElement {
  const list = element("ul", "rv-cache-entries");
  for (const item of contents.items) {
    const line = element("li", "rv-cache-entry");
    const name = element("span", "rv-cache-entry-name", item.name);
    name.title = item.path;
    line.append(name, element("span", "rv-cache-entry-size", item.size));
    list.append(line);
  }
  for (const words of contents.lines) {
    list.append(element("li", "rv-cache-entries-note", words));
  }
  return list;
}

/** One row, and its contents under it while open. */
function rowLines(row: RowView, busy: boolean, act: Act): HTMLElement[] {
  const line = element("tr", "rv-cache-row");
  line.dataset["key"] = row.key;
  const tick = element("td", "rv-cache-tick");
  if (row.tickable) {
    const box = element("input", "rv-cache-box");
    box.type = "checkbox";
    box.checked = row.ticked;
    // Nothing is ticked while its size is still measured.
    box.disabled = busy || row.measuring !== null;
    box.dataset["focus"] = `tick:${row.key}`;
    box.setAttribute("aria-label", `Clear ${row.name}`);
    if (row.measuring !== null) {
      box.title = row.measuring;
    } else if (row.warning !== null) {
      box.title = "Only by hand: tick it yourself";
    }
    box.addEventListener("change", () => act({ does: "tick", key: row.key, on: box.checked }));
    tick.append(box);
  }
  const name = element("td", "rv-cache-name");
  name.append(element("span", "rv-cache-label", row.name));
  for (const path of row.paths) {
    name.append(element("small", "rv-cache-path", path));
  }
  name.append(element("small", "rv-cache-count", row.count));
  if (row.reason !== null) {
    name.append(element("small", "rv-cache-reason", row.reason));
  }
  if (row.warning !== null) {
    name.append(element("small", "rv-cache-warning", row.warning));
  }
  const size = element("td", "rv-cache-r");
  size.append(element("span", "rv-cache-size", row.size));
  if (row.contentsButton !== null) {
    size.append(" ", button("rv-cache-contents rv-caches-btn2 rv-caches-small", row.contentsButton, `contents:${row.key}`, () => act({ does: "contents", key: row.key })));
  }
  line.append(tick, name, size);
  if (row.contents === null) {
    return [line];
  }
  const more = element("tr", "rv-cache-contents-row");
  more.dataset["key"] = row.key;
  const cell = element("td", "rv-cache-contents-cell");
  cell.colSpan = 3;
  cell.append(contentsList(row.contents));
  more.append(cell);
  return [line, more];
}

/** The question before Clear, in place under it. */
function question(asked: NonNullable<CachesView["question"]>, act: Act): HTMLElement {
  const box = element("div", "rv-caches-question");
  box.setAttribute("role", "alertdialog");
  const said = element("div", "rv-caches-question-text", asked.text);
  const list = element("ul", "rv-caches-question-list");
  for (const item of asked.items) {
    list.append(element("li", "rv-caches-question-item", item));
  }
  said.append(list);
  if (asked.note !== null) {
    said.append(element("div", "rv-caches-question-note", asked.note));
  }
  const actions = element("div", "rv-caches-question-actions");
  actions.append(
    button("rv-caches-yes rv-caches-danger", "Delete", "yes", () => act({ does: "yes" })),
    button("rv-caches-no rv-caches-btn2", "Cancel", "no", () => act({ does: "no" })),
  );
  box.append(said, actions);
  return box;
}

/** The whole card. */
export function cachesCard(view: CachesView, act: Act): HTMLElement {
  const card = element("section", "rv-caches-card");
  const title = element("h3", "rv-caches-title");
  title.append(element("span", "rv-caches-heading", "Caches"));
  if (view.free !== null) {
    title.append(element("span", "rv-caches-pill rv-caches-free", view.free));
  }
  title.append(button("rv-caches-refresh rv-caches-btn2", view.refreshButton, "refresh", () => act({ does: "refresh" }), view.busy));
  card.append(title);
  for (const words of [view.status, view.refreshing]) {
    if (words !== null) {
      card.append(element("div", "rv-caches-status", words));
    }
  }
  if (view.rows.length > 0) {
    const table = element("table", "rv-caches-table");
    for (const row of view.rows) {
      table.append(...rowLines(row, view.busy, act));
    }
    if (view.total !== null) {
      const total = element("tr", "rv-cache-total-row");
      const label = element("td", "rv-cache-name");
      label.append(element("b", "", "Total"));
      const size = element("td", "rv-cache-r");
      size.append(element("b", "rv-caches-total", view.total));
      total.append(element("td", ""), label, size);
      table.append(total);
    }
    card.append(table);
  }
  const actions = element("div", "rv-caches-actions");
  actions.append(button("rv-caches-clear rv-caches-danger", "Clear", "clear", () => act({ does: "clear" }), !view.canClear));
  card.append(actions);
  if (view.question !== null) {
    card.append(question(view.question, act));
  }
  if (view.outcome !== null) {
    const shown = element("div", `rv-caches-outcome ${view.outcome.kind === "ok" ? "rv-caches-done" : "rv-caches-warn"}`);
    shown.setAttribute("role", "status");
    shown.append(...view.outcome.lines.map((line) => element("div", "rv-caches-outcome-line", line)));
    card.append(shown);
  }
  return card;
}
