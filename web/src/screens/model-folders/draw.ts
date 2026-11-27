// Draws the Model folders screen (S-20.41) as the approved sketch
// sketches/model-folders-v2.html draws its card: the title, the note, one
// row per folder (its path, "For this run only (--scan-dir)" under a
// `--scan-dir` folder, the status pill or "Not applied yet", the count,
// "include subfolders" and Remove), "Type a folder path" with Add and
// Browse… (which opens the folder window, folder-window.ts), and the suggested
// chips. Everything from the Gateway is set as text. The rows are drawn
// afresh only when they changed, so a click is never lost to a redraw;
// the typed path is never redrawn. Each change redraws them twice (waiting,
// then done), so a switch the Gateway refused is put back.

import { element } from "../../core/frame.ts";
import { notify } from "../../core/notices.ts";
import type { Stop } from "../../core/store.ts";
import { changes } from "../../services/changes.ts";
import { scanFolders, stagedScanDirs, suggestedFolders } from "../../services/scan-folders.ts";
import { settings } from "../../services/stage-settings.ts";
import { type FoldersView, type ModelFolders, openModelFolders } from "./controller.ts";
import { addBox } from "./add-box.ts";
import { type FolderWindow, openFolderWindow } from "./folder-window.ts";
import { drawFolderWindow } from "./folder-window-draw.ts";
import { browseFolder } from "../../services/folder-browser.ts";
import { SCAN_DIRS, scanDirsChange } from "./edits.ts";
import { NOT_APPLIED, NO_SUGGESTIONS, RUN_ONLY, type RowView } from "./view.ts";

import "./model-folders.css";

/** The card's note (the approved sketch). */
export const NOTE = "Folders the Gateway looks in for model files you already have. Nothing in them is moved or changed.";

/** One folder's row. */
function rowLine(row: RowView, busy: boolean, act: () => ModelFolders | undefined): HTMLElement {
  const line = element("tr", "rv-folders-row");
  const path = element("td", "rv-folders-path", row.path);
  if (row.runOnly) {
    path.append(element("small", "rv-folders-run", RUN_ONLY));
  }
  const state = element("td", "rv-folders-state");
  state.append(
    row.status === null
      ? element("span", "rv-folders-pill rv-tone-warn rv-folders-pending", NOT_APPLIED)
      : element("span", `rv-folders-pill rv-tone-${row.status.tone}`, row.status.label),
  );
  const sub = element("td", "rv-folders-subcell");
  const label = element("label", "rv-folders-sub");
  const box = element("input", "rv-folders-box");
  box.type = "checkbox";
  box.checked = row.subfolders;
  box.disabled = row.runOnly || busy;
  const index = row.index;
  if (index !== null) {
    box.addEventListener("change", () => void act()?.subfolders(index, row.path, box.checked));
  }
  label.append(box, " include subfolders");
  sub.append(label);
  const end = element("td", "rv-folders-r");
  if (index !== null) {
    const remove = element("button", "rv-folders-btn2 rv-folders-remove", "Remove");
    remove.type = "button";
    remove.disabled = busy;
    remove.addEventListener("click", () => void act()?.remove(index, row.path));
    end.append(remove);
  }
  line.append(path, state, element("td", "rv-folders-count", row.count), sub, end);
  return line;
}

/** Browse…, opening the folder window over `screen`; `stage` stages the folder chosen. */
function browseButton(screen: HTMLElement, stage: (path: string) => Promise<unknown>): { readonly button: HTMLElement; close(): void } {
  let closeWindow: (() => void) | undefined;
  const button = element("button", "rv-folders-btn2 rv-folders-browse", "Browse…");
  button.type = "button";
  button.addEventListener("click", () => {
    if (closeWindow !== undefined) {
      return;
    }
    let shown: FolderWindow | undefined;
    const drawing = drawFolderWindow(screen.ownerDocument, {
      up: () => shown?.up(),
      open: (index) => shown?.open(index),
      showHidden: (on) => shown?.showHidden(on),
      choose: () => shown?.choose() ?? Promise.resolve(),
      cancel: () => shown?.cancel(),
    });
    screen.append(drawing.element);
    closeWindow = () => shown?.cancel();
    shown = openFolderWindow(
      {
        browse: browseFolder,
        stage,
        closed() {
          drawing.element.remove();
          closeWindow = undefined;
          button.focus();
        },
      },
      (view) => drawing.show(view),
    );
    drawing.element.querySelector<HTMLElement>(".rv-folders-cancel")?.focus();
  });
  return { button, close: () => closeWindow?.() };
}

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const card = element("div", "rv-folders-card");
  const rows = element("tbody", "rv-folders-rows");
  const table = element("table", "rv-folders-table");
  table.append(rows);
  let opened: ModelFolders | undefined;
  const act = (): ModelFolders | undefined => opened;
  // No form: Workshop's frame never submits one (add-box.ts).
  const adding = addBox(host.ownerDocument, (typed) => act()?.addTyped(typed) ?? Promise.resolve(false));
  const chips = element("div", "rv-folders-chips");
  const screen = element("div", "rv-folders-screen");
  const browsing = browseButton(screen, (path) => act()?.addChip(path) ?? Promise.resolve(false));
  adding.box.append(browsing.button);
  card.append(
    element("h3", "rv-folders-title", "Model folders"),
    element("div", "rv-folders-note", NOTE),
    table,
    adding.box,
    element("div", "rv-folders-suggested", "Suggested:"),
    chips,
  );
  screen.append(card);
  host.append(screen);

  let drawn = "";
  const show = (view: FoldersView): void => {
    adding.busy(view.busy);
    const text = JSON.stringify(view);
    if (text === drawn) {
      return;
    }
    drawn = text;
    rows.replaceChildren(...view.rows.map((row) => rowLine(row, view.busy, act)));
    chips.replaceChildren(
      ...view.chips.map((folder) => {
        const chip = element("button", "rv-folders-chip", `+ ${folder}`);
        chip.type = "button";
        chip.disabled = view.busy;
        chip.addEventListener("click", () => void act()?.addChip(folder));
        return chip;
      }),
    );
    if (view.noSuggestions) {
      chips.append(element("span", "rv-folders-none", NO_SUGGESTIONS));
    }
  };

  opened = openModelFolders(
    {
      folders: scanFolders,
      staged: {
        now: () => stagedScanDirs(changes.now()),
        watch: (watcher) => changes.watch((now) => watcher(stagedScanDirs(now))),
      },
      suggested: suggestedFolders,
      stage: (edit) => settings.stage(SCAN_DIRS, scanDirsChange(edit)),
      notify: (text) => notify("error", text),
    },
    show,
  );
  return () => {
    browsing.close();
    opened?.stop();
  };
}
