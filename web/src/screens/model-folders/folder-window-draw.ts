// Draws the folder window (S-20.41) as the approved sketches draw it: over
// the page, "Choose a folder", the folder shown, then a list of "← Up" and
// each subfolder (or "No folders here"), "Show hidden folders", "Use this
// folder" and Cancel. A failure's words show inside the window (decision
// 528). Every value from the Gateway is set as text; there is no form
// (Workshop's frame is sandboxed without forms, add-box.ts). Built on the
// document it is given; the list is drawn afresh only when it changed.

import type { FolderWindow, WindowView } from "./folder-window.ts";
import { NO_FOLDERS } from "./folder-window.ts";

export type { FolderWindow, WindowView };

/** The window's title (the approved sketches). */
export const WINDOW_TITLE = "Choose a folder";

/** The drawn window, and what shows each view. */
export interface WindowDrawing {
  readonly element: HTMLElement;
  show(view: WindowView): void;
}

/** The window on `doc`, its controls doing `act`'s. */
export function drawFolderWindow(doc: Document, act: FolderWindow): WindowDrawing {
  const made = <K extends keyof HTMLElementTagNameMap>(tag: K, className: string, text?: string): HTMLElementTagNameMap[K] => {
    const node = doc.createElement(tag);
    node.className = className;
    if (text !== undefined) {
      node.textContent = text;
    }
    return node;
  };
  const button = (className: string, text: string, onClick: () => void): HTMLButtonElement => {
    const node = made("button", className, text);
    node.type = "button";
    node.addEventListener("click", onClick);
    return node;
  };

  const background = made("div", "rv-folders-modal-bg");
  const dialog = made("div", "rv-folders-modal");
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  const title = made("h3", "rv-folders-modal-title", WINDOW_TITLE);
  title.id = "rv-folders-modal-title";
  dialog.setAttribute("aria-labelledby", title.id);
  const crumbs = made("div", "rv-folders-crumbs");
  const message = made("div", "rv-folders-message");
  message.setAttribute("role", "alert");
  message.hidden = true;
  const folders = made("div", "rv-folders-list");
  const hiddenLabel = made("label", "rv-folders-hidden");
  const hiddenBox = made("input", "rv-folders-box");
  hiddenBox.type = "checkbox";
  hiddenBox.addEventListener("change", () => act.showHidden(hiddenBox.checked));
  hiddenLabel.append(hiddenBox, " Show hidden folders");
  const choose = button("rv-folders-btn rv-folders-use", "Use this folder", () => void act.choose());
  choose.disabled = true;
  const cancel = button("rv-folders-btn2 rv-folders-cancel", "Cancel", () => act.cancel());
  const actions = made("div", "rv-folders-actions");
  actions.append(choose, cancel);
  dialog.append(title, crumbs, message, folders, hiddenLabel, actions);
  background.append(dialog);

  let drawn = "";
  return {
    element: background,
    show(view) {
      crumbs.textContent = view.where;
      message.textContent = view.message ?? "";
      message.hidden = view.message === null;
      hiddenBox.checked = view.hidden;
      choose.disabled = !view.canUse;
      const list = JSON.stringify([view.up, view.folders, view.empty]);
      if (list === drawn) {
        return;
      }
      drawn = list;
      const rows: HTMLElement[] = [];
      if (view.up) {
        rows.push(button("rv-folders-entry rv-folders-up", "← Up", () => act.up()));
      }
      view.folders.forEach((name, index) => {
        rows.push(button("rv-folders-entry", `📁 ${name}`, () => act.open(index)));
      });
      if (view.empty) {
        rows.push(made("div", "rv-folders-empty", NO_FOLDERS));
      }
      folders.replaceChildren(...rows);
    },
  };
}
