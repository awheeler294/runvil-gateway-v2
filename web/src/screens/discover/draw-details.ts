// Draws the selected repo (S-20.16 to S-20.18): its picture, name and owner,
// "✓ Already downloaded", its downloads, likes, update date and tags, then
// "Available GGUF quantizations": one row per version with its quant,
// "Recommended", "<n> parts", size, fit badge and action (a progress bar
// with ✕, "✓ Downloaded", "No disk space" or "↓ Download"). The repo's part
// is drawn again only when the repo changes, and each version's row is kept
// and changed in place, so the progress shown every second never replaces
// a button under the mouse. Everything from Hugging Face is set as text,
// except the "README" below, the model card cleaned first (draw-card.ts).

import { element } from "../../core/frame.ts";
import type { Stop } from "../../core/store.ts";
import type { DetailsView, VersionsView } from "./controller.ts";
import { drawCard } from "./draw-card.ts";
import { avatar } from "./draw-list.ts";
import type { Action, VersionRow } from "./versions.ts";

/** What the table's buttons do. */
export interface TableActions {
  download(source: string): void;
  cancel(id: number): void;
}

/** The notes in the table's place (S-20.16). */
const NOTES: Record<"loading" | "none" | "failed", string> = {
  loading: "Loading quant sizes…",
  none: "No GGUF files listed in this repo.",
  failed: "Could not load quant sizes for this repo.",
};

/** Sets `text` on `shown` only when it differs. */
function text(shown: HTMLElement, words: string): void {
  if (shown.textContent !== words) {
    shown.textContent = words;
  }
}

/** The action cell's contents for `action` of the row of `source`. */
function actionContents(action: Action, source: string, act: TableActions): HTMLElement {
  if (action.kind === "progress") {
    const box = element("span", "rv-q-progress");
    const bar = element("progress", "rv-q-bar");
    bar.max = 100;
    bar.value = action.percent;
    box.append(bar, element("span", "rv-q-pct", `${action.percent}%`));
    if (action.cancel !== null) {
      const id = action.cancel;
      const cancel = element("button", "rv-q-cancel", "✕");
      cancel.type = "button";
      // Pressed once, it waits for the list to be asked again (S-20.18).
      cancel.disabled = action.cancelling;
      cancel.title = "Cancel";
      cancel.setAttribute("aria-label", "Cancel the download");
      cancel.addEventListener("click", () => {
        cancel.disabled = true;
        act.cancel(id);
      });
      box.append(cancel);
    }
    return box;
  }
  if (action.kind === "downloaded") {
    return element("span", "rv-disc-have", "✓ Downloaded");
  }
  if (action.kind === "no-disk") {
    const full = element("span", "rv-q-nodisk", "No disk space");
    full.title = "Not enough free disk space";
    return full;
  }
  const button = element("button", "rv-q-download", "↓ Download");
  button.type = "button";
  button.disabled = action.busy;
  button.addEventListener("click", () => act.download(source));
  return button;
}

/** A version's row, kept while its repo shows; gives what updates it. */
function versionRow(row: VersionRow, act: TableActions): { element: HTMLElement; set(row: VersionRow): void } {
  const made = element("div", "rv-q-row");
  const name = element("span", "rv-q-name");
  const size = element("span", "rv-q-size");
  const fit = element("span", "rv-q-fit");
  const cell = element("span", "rv-q-action");
  made.append(name, size, fit, cell);
  let nameShown = "";
  let actionShown = "";
  const set = (next: VersionRow): void => {
    const nameText = JSON.stringify([next.quant, next.recommended, next.parts]);
    if (nameText !== nameShown) {
      nameShown = nameText;
      name.replaceChildren(element("span", "rv-q-quant", next.quant));
      if (next.recommended) {
        name.append(element("span", "rv-q-rec", "Recommended"));
      }
      if (next.parts !== null) {
        name.append(element("span", "rv-q-parts", next.parts));
      }
    }
    text(size, next.size);
    fit.hidden = next.fit === null;
    text(fit, next.fit?.label ?? "");
    fit.className = next.fit === null ? "rv-q-fit" : `rv-q-fit rv-q-fit-${next.fit.tone}`;
    const action = next.action;
    const bar = cell.querySelector("progress");
    const pct = cell.querySelector(".rv-q-pct");
    const progressKey = action.kind === "progress" ? `progress ${action.cancel} ${action.cancelling}` : "";
    if (action.kind === "progress" && actionShown === progressKey && bar !== null && pct !== null) {
      bar.value = action.percent;
      text(pct as HTMLElement, `${action.percent}%`);
    } else {
      const actionText = action.kind === "progress" ? progressKey : JSON.stringify(action);
      if (actionText !== actionShown) {
        actionShown = actionText;
        cell.replaceChildren(actionContents(action, next.source, act));
      }
    }
  };
  set(row);
  return { element: made, set };
}

/** Draws the panel into `host`; gives what shows a view (`null`: none), and the stop. */
export function drawDetails(host: HTMLElement, act: TableActions): { show(view: DetailsView | null): void; stop: Stop } {
  let repo: string | null = null;
  let headShown = "";
  const head = element("div", "rv-disc-d-head");
  const specs = element("div", "rv-disc-specs");
  const tags = element("div", "rv-disc-tags");
  const section = element("h3", "rv-q-title");
  const hiddenNote = element("span", "rv-q-hidden");
  const note = element("p", "rv-disc-note");
  const table = element("div", "rv-q-table");
  const card = drawCard();
  const rows = new Map<string, ReturnType<typeof versionRow>>();
  const tableHead = element("div", "rv-q-row rv-q-head");
  for (const label of ["Quant", "Size", "Fit", "Actions"]) {
    tableHead.append(element("span", "", label));
  }

  const showVersions = (versions: VersionsView): void => {
    note.hidden = versions.kind === "table";
    table.hidden = versions.kind !== "table";
    section.hidden = versions.kind !== "table";
    if (versions.kind !== "table") {
      text(note, NOTES[versions.kind]);
      return;
    }
    hiddenNote.hidden = versions.hidden === 0;
    text(hiddenNote, versions.hidden === 0 ? "" : `${versions.hidden} too large, hidden`);
    const elements: HTMLElement[] = [tableHead];
    const keep = new Set<string>();
    for (const row of versions.rows) {
      keep.add(row.source);
      const known = rows.get(row.source);
      if (known === undefined) {
        const made = versionRow(row, act);
        rows.set(row.source, made);
        elements.push(made.element);
      } else {
        known.set(row);
        elements.push(known.element);
      }
    }
    for (const source of [...rows.keys()].filter((one) => !keep.has(one))) {
      rows.delete(source);
    }
    // Only reordered or changed rows move; the others stay as they are.
    if (elements.some((one, index) => table.children[index] !== one) || table.children.length !== elements.length) {
      table.replaceChildren(...elements);
    }
  };

  const show = (view: DetailsView | null): void => {
    if (view === null) {
      repo = null;
      card.show(null);
      host.replaceChildren();
      return;
    }
    if (view.id !== repo) {
      repo = view.id;
      rows.clear();
      table.replaceChildren();
      const names = element("div", "rv-disc-d-names");
      names.append(element("h2", "rv-disc-d-title", view.name), element("div", "rv-disc-d-owner", view.owner));
      head.replaceChildren(avatar(view.owner, 46, "rv-disc-d-mark"), names);
      section.replaceChildren("Available GGUF quantizations", hiddenNote);
      host.replaceChildren(head, specs, tags, section, note, table, card.element);
      headShown = "";
    }
    const headText = JSON.stringify([view.downloaded, view.downloads, view.likes, view.updated, view.tags]);
    if (headText !== headShown) {
      headShown = headText;
      const shown: HTMLElement[] = [];
      if (view.downloaded) {
        shown.push(element("span", "rv-disc-spec rv-disc-spec-have", "✓ Already downloaded"));
      }
      for (const [value, words] of [
        [view.downloads, " downloads"],
        [view.likes, " likes"],
      ] as const) {
        if (value !== null) {
          const spec = element("span", "rv-disc-spec");
          spec.append(element("b", "", value), words);
          shown.push(spec);
        }
      }
      if (view.updated !== null) {
        const spec = element("span", "rv-disc-spec", "updated ");
        spec.append(element("b", "", view.updated));
        shown.push(spec);
      }
      specs.replaceChildren(...shown);
      tags.replaceChildren(...view.tags.map((tag) => element("span", "rv-disc-tag", tag)));
      tags.hidden = view.tags.length === 0;
    }
    showVersions(view.versions);
    card.show(view.card);
  };
  return { show, stop: card.stop };
}
