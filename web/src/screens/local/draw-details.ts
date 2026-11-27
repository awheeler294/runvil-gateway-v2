// Draws the selected model's panel (S-20.10 to S-20.13): its title and
// author, the "Vision" and context tags, one row with the quant, the size,
// the fit badge and the button, then "Unload", "Remove from disk" with
// "Frees <n> GB" (or its note when greyed) and, once pressed, its own
// confirmation with Remove and Cancel, "Show in Explorer" (S-20.34) with
// what it says once the file manager opened, and a failed model's error
// with the link to its log under it (decision 538; inside Workshop's panel
// the sketch's words instead, since the log routes answer the sign-in
// cookie only, S-21.2).
// Its elements are made once and only their words and states change, so
// the progress shown every 0.7 s never replaces a button under the mouse
// and a click is never lost (as S-20.9 asks of the list). Everything from
// the Gateway is set as text.

import { element } from "../../core/frame.ts";
import type { Mode } from "../../core/registry.ts";
import { failedLoadExtra } from "../../services/log-links.ts";
import type { Button, DetailsView, Does } from "./details.ts";

import "./details.css";

/** Shows or hides `shown`. */
function showIf(shown: HTMLElement, visible: boolean): void {
  shown.hidden = !visible;
}

/** A button whose words, state and action follow the view. */
function liveButton(className: string, press: (does: Does) => void): { element: HTMLButtonElement; set(button: Button | null): void } {
  const made = element("button", className);
  made.type = "button";
  let does: Does | null = null;
  made.addEventListener("click", () => {
    if (does !== null) {
      press(does);
    }
  });
  return {
    element: made,
    set(button) {
      showIf(made, button !== null);
      does = button?.does ?? null;
      made.disabled = does === null;
      if (made.textContent !== (button?.label ?? "")) {
        made.textContent = button?.label ?? "";
      }
    },
  };
}

/** Sets `text` on `shown` only when it differs. */
function text(shown: HTMLElement, words: string): void {
  if (shown.textContent !== words) {
    shown.textContent = words;
  }
}

/** Draws the panel into `host`; gives what shows a view (`null`: none). */
export function drawDetails(host: HTMLElement, press: (does: Does) => void, mode: Mode): (view: DetailsView | null) => void {
  const head = element("div", "rv-local-d-head");
  const logo = element("span", "rv-local-d-logo");
  const image = element("img", "");
  image.src = "icons/runvil-icon.png";
  image.alt = "";
  image.width = 34;
  image.height = 34;
  logo.append(image);
  const names = element("div", "rv-local-d-names");
  const title = element("h2", "rv-local-d-title");
  const author = element("div", "rv-local-d-author");
  names.append(title, author);
  head.append(logo, names);
  const tags = element("div", "rv-local-tags");
  const quant = element("div", "rv-local-quant");
  const q = element("span", "rv-local-q");
  const size = element("span", "rv-local-size");
  const fit = element("span", "rv-fit");
  const action = liveButton("rv-local-action", press);
  const note = element("span", "rv-local-note");
  quant.append(q, size, fit, action.element, note);
  const manage = element("div", "rv-local-manage");
  const unload = liveButton("rv-local-unload", press);
  const reveal = liveButton("rv-local-reveal", press);
  const remove = liveButton("rv-local-remove", press);
  const frees = element("span", "rv-local-frees");
  const removeNote = element("span", "rv-local-note");
  manage.append(unload.element, reveal.element, remove.element, frees, removeNote);
  const revealed = element("p", "rv-local-revealed");
  revealed.setAttribute("role", "status");
  const confirm = element("div", "rv-local-confirm");
  confirm.setAttribute("role", "alertdialog");
  const question = element("p", "rv-local-question");
  const yes = liveButton("rv-local-confirm-remove", press);
  const no = liveButton("rv-local-confirm-cancel", press);
  confirm.append(question, yes.element, no.element);
  const error = element("p", "rv-local-error");
  error.setAttribute("role", "status");
  const errorLog = element("p", "rv-local-error-log");
  const logLink = element("button", "rv-local-log-link");
  logLink.type = "button";
  let openLog: (() => void) | null = null;
  logLink.addEventListener("click", () => openLog?.());
  const logAside = element("span", "rv-local-log-aside");
  errorLog.append(logLink, logAside);
  const parts = [head, tags, quant, manage, revealed, confirm, error, errorLog];
  let tagsShown = "";
  return (view) => {
    if (view === null) {
      host.replaceChildren();
      return;
    }
    if (host.firstChild !== head) {
      host.replaceChildren(...parts);
    }
    text(title, view.title);
    text(author, view.author);
    const tagText = JSON.stringify(view.tags);
    if (tagText !== tagsShown) {
      tagsShown = tagText;
      tags.replaceChildren(
        ...view.tags.map((tag) => element("span", tag === "Vision" ? "rv-local-tag rv-vision" : "rv-local-tag", tag)),
      );
    }
    showIf(tags, view.tags.length > 0);
    text(q, view.quant);
    text(size, view.size ?? "—");
    showIf(fit, view.fit !== null);
    text(fit, view.fit?.label ?? "");
    fit.className = view.fit === null ? "rv-fit" : `rv-fit rv-fit-${view.fit.tone}`;
    action.set(view.button);
    // Green while loaded ("✓ Loaded"), as the design has it.
    action.element.classList.toggle("rv-on", view.button?.does === "unload" || view.button?.label === "✓ Loaded");
    showIf(note, view.button === null && view.note !== null);
    text(note, view.note ?? "");
    unload.set(view.unload);
    reveal.set(view.reveal);
    showIf(revealed, view.revealed !== null);
    text(revealed, view.revealed ?? "");
    remove.set(view.remove);
    showIf(frees, view.frees !== null);
    text(frees, view.frees ?? "");
    showIf(removeNote, view.removeNote !== null);
    text(removeNote, view.removeNote ?? "");
    showIf(manage, view.unload !== null || view.reveal !== null || view.remove !== null);
    showIf(confirm, view.confirm !== null);
    text(question, view.confirm ?? "");
    yes.set(view.confirm === null ? null : { label: "Remove", does: "confirm-remove" });
    no.set(view.confirm === null ? null : { label: "Cancel", does: "cancel-remove" });
    showIf(error, view.error !== null);
    text(error, view.error ?? "");
    const extra = view.error === null ? null : failedLoadExtra(view.name, view.error, mode);
    showIf(errorLog, extra !== null);
    openLog = extra?.link?.open ?? null;
    showIf(logLink, extra?.link !== undefined);
    text(logLink, extra?.link === undefined ? "" : `${extra.link.label} →`);
    showIf(logAside, extra?.aside !== undefined);
    text(logAside, extra?.aside ?? "");
  };
}
