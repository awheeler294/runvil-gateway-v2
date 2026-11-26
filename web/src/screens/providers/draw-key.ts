// Draws the key box of Add a model, Remote (S-20.20, S-20.29, decision
// 483) and Remove's question (S-20.20), as the owner's design and the
// approved sketch draw them. The key box is made once and moved into each
// redrawn panel, so what the owner types is never lost to a redraw and is
// never part of what the screen shows: it stays only in the box, a plain
// text box whose characters are masked (decision 483: no password field,
// which could wake Chrome's password manager), with autofill and spelling
// help off. Connect hands the typed key straight to the call; the box is
// cleared when the answer comes (kept only after a 412), on Cancel, and
// whenever it closes. The key is never set as an attribute, logged or kept.

import { element } from "../../core/frame.ts";
import type { KeyBoxView } from "./view.ts";

/** What the key box's buttons do. */
export interface KeyActions {
  /** Connect with the typed key; says whether the box keeps it. */
  connect(key: string): Promise<"keep" | "clear">;
  cancel(): void;
}

/** What Remove's question does. */
export interface QuestionActions {
  remove(): void;
  cancelRemove(): void;
}

/** The focus key of a control, so it is focused again after a redraw (as draw-panel.ts). */
export const FOCUS = "data-rv-focus";

/** The key box, made once. */
export interface KeyBox {
  readonly element: HTMLElement;
  /** Shows `view`'s words; `busy`: Connect and Cancel wait for the answer. */
  show(view: KeyBoxView, busy: boolean): void;
  /** Empties the box (it closed). */
  clear(): void;
  /** Puts the cursor in the box. */
  focus(): void;
}

/** A button with `words`. */
function button(className: string, words: string, act: () => void): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.setAttribute(FOCUS, className);
  made.addEventListener("click", act);
  return made;
}

/** Makes the key box on `actions`. */
export function makeKeyBox(actions: KeyActions): KeyBox {
  const box = element("div", "rv-prov-keyfield");
  const label = element("label", "rv-prov-kf-label");
  const input = element("input", "rv-prov-kf-input");
  input.type = "text";
  input.id = "rv-prov-key";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.setAttribute("autocapitalize", "off");
  input.setAttribute("autocorrect", "off");
  input.setAttribute(FOCUS, "key");
  label.htmlFor = input.id;
  const message = element("span", "rv-prov-kf-err");
  message.setAttribute("role", "alert");
  // The box is emptied when the answer comes, even if the call failed in
  // some other way; only a 412 keeps the typed key (S-20.29).
  const connect = async (): Promise<void> => {
    let after: "keep" | "clear" = "clear";
    try {
      after = await actions.connect(input.value);
    } finally {
      if (after !== "keep") {
        input.value = "";
      }
    }
  };
  const connectButton = button("rv-prov-connect", "Connect", () => void connect().catch(() => undefined));
  const cancelButton = button("rv-prov-kf-cancel", "Cancel", () => {
    input.value = "";
    actions.cancel();
  });
  input.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      void connect().catch(() => undefined);
    }
  });
  const buttons = element("div", "rv-prov-kf-actions");
  buttons.append(connectButton, cancelButton);
  const note = element("div", "rv-prov-kf-note");
  box.append(label, input, message, buttons, note);
  return {
    element: box,
    show(view, busy) {
      label.textContent = view.label;
      input.placeholder = view.placeholder;
      input.classList.toggle("rv-err", view.message !== null);
      message.textContent = view.message ?? "";
      message.hidden = view.message === null;
      note.textContent = view.note;
      connectButton.disabled = busy;
      cancelButton.disabled = busy;
    },
    clear() {
      input.value = "";
    },
    focus() {
      input.focus();
    },
  };
}

/** Remove's question (`question`), with Remove and Cancel; `busy`: they wait. */
export function questionElement(question: string, busy: boolean, actions: QuestionActions): HTMLElement {
  const box = element("div", "rv-prov-confirm");
  box.append(element("p", "rv-prov-question", question));
  const buttons = element("div", "rv-prov-kf-actions");
  const remove = button("rv-prov-confirm-remove", "Remove", () => actions.remove());
  const cancel = button("rv-prov-kf-cancel", "Cancel", () => actions.cancelRemove());
  remove.disabled = busy;
  buttons.append(remove, cancel);
  box.append(buttons);
  return box;
}
