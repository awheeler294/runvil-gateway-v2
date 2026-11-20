// Draws Discover's results (S-20.15): the head, then one row per result
// (the publisher's picture, the name cut at 30 characters with the whole
// name on hover, "✓ Downloaded", the owner, likes, downloads and the last
// update), or the note in their place. The rows are drawn again only when
// they changed, so a click is never lost to a redraw. Everything from
// Hugging Face is set as text; pictures come only from Hugging Face's
// avatars, falling back to the page's own mark (S-20.29).

import { element } from "../../core/frame.ts";
import type { DiscoverView, ResultRow } from "./controller.ts";
import { OWN_MARK, pictureSource } from "./search.ts";

/** Publishers whose picture failed: they are not asked again while the page is open. */
const failed = new Set<string>();

/** The publisher's picture of `owner`, `size` pixels, or the page's mark when it fails to load. */
export function avatar(owner: string, size: number, className: string): HTMLElement {
  const box = element("span", className);
  const image = element("img", "rv-disc-avatar");
  image.alt = "";
  image.width = size;
  image.height = size;
  image.loading = "lazy";
  image.referrerPolicy = "no-referrer";
  const source = pictureSource(owner, failed);
  if (source === OWN_MARK) {
    box.classList.add("rv-disc-own");
  } else {
    image.addEventListener(
      "error",
      () => {
        failed.add(owner);
        image.src = OWN_MARK;
        box.classList.add("rv-disc-own");
      },
      { once: true },
    );
  }
  image.src = source;
  box.append(image);
  return box;
}

/** One row; `mark` is its picture, kept across redraws. */
function rowElement(row: ResultRow, mark: HTMLElement, choose: (id: string) => void): HTMLLIElement {
  const item = element("li", row.selected ? "rv-disc-row rv-selected" : "rv-disc-row");
  const pick = element("button", "rv-disc-pick");
  pick.type = "button";
  if (row.selected) {
    pick.setAttribute("aria-current", "true");
  }
  pick.addEventListener("click", () => choose(row.id));
  const name = element("span", "rv-disc-name");
  const title = element("span", "rv-disc-title", row.text);
  if (row.text !== row.name) {
    title.title = row.name;
  }
  name.append(title);
  if (row.downloaded) {
    name.append(element("span", "rv-disc-have", "✓ Downloaded"));
  }
  const meta = element("span", "rv-disc-meta");
  meta.append(name, element("span", "rv-disc-owner", row.owner));
  const stats = element("span", "rv-disc-stats");
  const counts = element("span", "rv-disc-counts");
  if (row.likes !== null) {
    counts.append(element("span", "rv-disc-likes", `♥ ${row.likes}`));
  }
  if (row.downloads !== null) {
    counts.append(element("span", "rv-disc-downloads", `↓ ${row.downloads}`));
  }
  stats.append(counts, element("span", "rv-disc-updated", row.updated ?? ""));
  pick.append(mark, meta, stats);
  item.append(pick);
  return item;
}

/** Draws the list into `host`; gives what shows a view. */
export function drawList(host: HTMLElement, choose: (id: string) => void): (view: DiscoverView) => void {
  const head = element("div", "rv-disc-head");
  head.setAttribute("role", "status");
  const rows = element("ul", "rv-disc-rows");
  const note = element("p", "rv-disc-empty");
  host.append(head, rows, note);
  let drawn = "";
  // Each result's picture is made once and moved into its redrawn row.
  const marks = new Map<string, HTMLElement>();
  const markOf = (row: ResultRow): HTMLElement => {
    const known = marks.get(row.id);
    if (known !== undefined) {
      return known;
    }
    const made = avatar(row.owner, 40, "rv-disc-mark");
    marks.set(row.id, made);
    return made;
  };
  return (view) => {
    if (head.textContent !== view.head) {
      head.textContent = view.head;
    }
    const shown = view.list.kind === "rows" ? view.list.rows : [];
    note.hidden = view.list.kind !== "note";
    note.textContent = view.list.kind === "note" ? view.list.text : "";
    head.hidden = view.list.kind === "note";
    const text = JSON.stringify(shown);
    if (text !== drawn) {
      drawn = text;
      const ids = new Set(shown.map((row) => row.id));
      for (const id of [...marks.keys()].filter((one) => !ids.has(one))) {
        marks.delete(id);
      }
      rows.replaceChildren(...shown.map((row) => rowElement(row, markOf(row), choose)));
    }
  };
}
