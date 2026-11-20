// Draws the Local list (S-20.9): the filters above it, the count, and one
// row per model (the page's own mark, the title cut with the whole title on
// hover, the author, the "● Loaded" chip, "Loading…" or "Downloading…").
// A part is drawn again only when what it shows changed, so a click is
// never lost to a redraw. Everything from the Gateway is set as text.

import { element } from "../../core/frame.ts";
import type { LocalView } from "./controller.ts";
import { FILTERS, type Filter, type RowView } from "./list.ts";

import "./list.css";

/** What the list's clicks do. */
export interface ListActions {
  filter(filter: Filter): void;
  choose(name: string): void;
}

/** The page's own mark, for a row (publishers' pictures come with S-20.29). */
function mark(): HTMLElement {
  const box = element("span", "rv-local-mark");
  const image = element("img", "");
  image.src = "icons/runvil-icon.png";
  image.alt = "";
  image.width = 28;
  image.height = 28;
  box.append(image);
  return box;
}

/** One row. */
function rowElement(row: RowView, actions: ListActions): HTMLLIElement {
  const item = element("li", row.selected ? "rv-local-row rv-selected" : "rv-local-row");
  const pick = element("button", "rv-local-pick");
  pick.type = "button";
  if (row.selected) {
    pick.setAttribute("aria-current", "true");
  }
  pick.addEventListener("click", () => actions.choose(row.name));
  const name = element("span", "rv-local-name");
  const title = element("span", "rv-local-title", row.text);
  if (row.whole !== null) {
    title.title = row.whole;
  }
  name.append(title);
  if (row.loaded) {
    name.append(element("span", "rv-local-live", "● Loaded"));
  }
  if (row.status !== null) {
    name.append(element("span", "rv-local-status", row.status));
  }
  const meta = element("span", "rv-local-meta");
  meta.append(name, element("span", "rv-local-author", row.author));
  pick.append(mark(), meta);
  item.append(pick);
  return item;
}

/** Draws the filters into `controls` and the list into `host`; gives what shows a view. */
export function drawList(controls: HTMLElement, host: HTMLElement, actions: ListActions): (view: LocalView) => void {
  const group = element("div", "rv-local-filters");
  group.setAttribute("role", "group");
  group.setAttribute("aria-label", "Show");
  const buttons = new Map<Filter, HTMLButtonElement>();
  for (const filter of FILTERS) {
    const button = element("button", "rv-local-filter", filter.label);
    button.type = "button";
    button.addEventListener("click", () => actions.filter(filter.id));
    buttons.set(filter.id, button);
    group.append(button);
  }
  controls.append(group);
  const head = element("div", "rv-local-head");
  const count = element("span", "rv-local-count");
  head.append(count);
  const rows = element("ul", "rv-local-rows");
  host.append(head, rows);
  let drawn = "";
  return (view) => {
    for (const [id, button] of buttons) {
      button.classList.toggle("rv-on", id === view.filter);
      button.setAttribute("aria-pressed", String(id === view.filter));
    }
    count.textContent = view.known ? view.count : "";
    const text = JSON.stringify(view.rows);
    if (text !== drawn) {
      drawn = text;
      rows.replaceChildren(...view.rows.map((row) => rowElement(row, actions)));
    }
  };
}
