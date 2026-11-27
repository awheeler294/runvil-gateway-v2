// "Are you sure?" before Try it sends a changing request (E-2.4; the
// owner's decision 537 and decision 550), as the approved sketch
// sketches/api-try-it.html draws it, over the page like the folder window
// (screens/model-folders/folder-window-draw.ts): what will change in plain
// words (a red edge for routes marked x-destructive), "The exact request",
// Cancel and the Yes button (red for x-destructive). Cancel is the default:
// it has the focus once drawn, and Enter (unless on Yes itself), Esc or a
// click outside the dialog cancel; Tab and Shift+Tab stay between Cancel and
// Yes. Everything is set as text.

import { element } from "../../core/frame.ts";
import type { Sure } from "../../services/try-words.ts";
import type { Press } from "./controller.ts";

/** The line under the buttons (the sketch's). */
export const CANCEL_DEFAULT = "Cancel is the default: Enter or Esc cancels.";

/** "Are you sure?" for `sure`, its buttons doing `act`'s. */
export function sureDialog(sure: Sure, act: (press: Press) => void): HTMLElement {
  const background = element("div", "rv-sure-bg");
  const dialog = element("div", "rv-sure");
  dialog.setAttribute("role", "dialog");
  dialog.setAttribute("aria-modal", "true");
  const title = element("h3", "rv-sure-title", "Are you sure?");
  title.id = "rv-sure-title";
  dialog.setAttribute("aria-labelledby", title.id);
  const cancel = element("button", "rv-sure-cancel", "Cancel");
  cancel.type = "button";
  cancel.addEventListener("click", () => act({ does: "try-cancel" }));
  const yes = element("button", sure.red ? "rv-sure-yes rv-sure-red" : "rv-sure-yes", sure.yes);
  yes.type = "button";
  yes.addEventListener("click", () => act({ does: "try-yes" }));
  const buttons = element("div", "rv-sure-btns");
  buttons.append(cancel, yes);
  dialog.append(
    title,
    element("p", sure.red ? "rv-sure-what rv-sure-danger" : "rv-sure-what", sure.words),
    element("div", "rv-sure-lbl", "The exact request"),
    element("pre", "rv-api-json rv-sure-request", sure.request),
    buttons,
    element("div", "rv-sure-small", CANCEL_DEFAULT),
  );
  dialog.addEventListener("keydown", (event) => {
    // The focus stays inside: Tab and Shift+Tab go between Cancel and Yes.
    if (event.key === "Tab") {
      event.preventDefault();
      (event.target === cancel ? yes : cancel).focus();
      return;
    }
    if (event.key === "Escape" || (event.key === "Enter" && event.target !== yes)) {
      event.preventDefault();
      act({ does: "try-cancel" });
    }
  });
  background.addEventListener("click", (event) => {
    if (event.target === background) {
      act({ does: "try-cancel" });
    }
  });
  background.append(dialog);
  // Once drawn into the page (the view is put in place right after), Cancel has the focus.
  queueMicrotask(() => cancel.focus());
  return background;
}
