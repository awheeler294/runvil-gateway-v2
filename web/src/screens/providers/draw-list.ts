// Draws Add a model, Remote's providers list (S-20.19): the head ("<n>
// providers"), then one row per provider (its mark, `display_name`, "No
// models yet", the tier chip, "<n> models" and " · stale"), or the note in
// their place. The rows are drawn again only when they changed, so a click
// is never lost to a redraw. Everything from the sheet is set as text
// (S-20.29); a logo is one of the page's own files (decision 478).

import { element } from "../../core/frame.ts";
import { type Mark, LIST_SIZE } from "./logos.ts";
import type { ProviderRow, ProvidersView } from "./view.ts";

/** A provider's mark in a tile of class `className`: its logo (`size` pixels), or two letters. */
export function markElement(mark: Mark, className: string, size: number): HTMLElement {
  const tile = element("span", className);
  tile.setAttribute("aria-hidden", "true");
  if (mark.kind === "letters") {
    tile.append(element("span", "rv-prov-letters", mark.text));
    return tile;
  }
  if (mark.tile === "light") {
    tile.classList.add("rv-prov-light");
  }
  const image = element("img", mark.rounded ? "rv-prov-logo rv-prov-rounded" : "rv-prov-logo");
  image.alt = "";
  image.width = size;
  image.height = size;
  image.src = mark.file;
  tile.append(image);
  return tile;
}

/** One row. */
function rowElement(row: ProviderRow, choose: (name: string) => void): HTMLLIElement {
  const item = element("li", "rv-prov-row");
  item.classList.toggle("rv-selected", row.selected);
  item.classList.toggle("rv-greyed", row.greyed);
  const pick = element("button", "rv-prov-pick");
  pick.type = "button";
  pick.disabled = row.greyed;
  if (row.selected) {
    pick.setAttribute("aria-current", "true");
  }
  pick.addEventListener("click", () => choose(row.name));
  const meta = element("span", "rv-prov-meta");
  meta.append(element("span", "rv-prov-name", row.displayName));
  if (row.noModels) {
    meta.append(element("span", "rv-prov-none", "No models yet"));
  }
  const stats = element("span", "rv-prov-stats");
  stats.append(
    element("span", `rv-prov-tier rv-tier-${row.tier.replace(/[^a-z]/g, "")}`, row.tierWord),
    element("span", "rv-prov-count", `${row.count}${row.stale ? " · stale" : ""}`),
  );
  pick.append(markElement(row.mark, "rv-prov-mark", LIST_SIZE), meta, stats);
  item.append(pick);
  return item;
}

/** Draws the list into `host`; gives what shows a view. */
export function drawList(host: HTMLElement, choose: (name: string) => void): (view: ProvidersView) => void {
  const head = element("div", "rv-prov-head");
  head.setAttribute("role", "status");
  const rows = element("ul", "rv-prov-rows");
  const note = element("p", "rv-prov-empty");
  host.append(head, rows, note);
  let drawn = "";
  return (view) => {
    if (head.textContent !== view.head) {
      head.textContent = view.head;
    }
    note.hidden = view.empty === null;
    note.textContent = view.empty ?? "";
    const text = JSON.stringify(view.rows);
    if (text !== drawn) {
      drawn = text;
      rows.replaceChildren(...view.rows.map((row) => rowElement(row, choose)));
    }
  };
}
