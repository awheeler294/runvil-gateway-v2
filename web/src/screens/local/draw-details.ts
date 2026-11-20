// Draws the selected model's panel (S-20.10, S-20.11): its title and
// author, the "Vision" and context tags, one row with the quant, the size,
// the fit badge and the button, then "Unload" and a failed model's error.
// Its elements are made once and only their words and states change, so
// the progress shown every 0.7 s never replaces a button under the mouse
// and a click is never lost (as S-20.9 asks of the list). Everything from
// the Gateway is set as text.

import { element } from "../../core/frame.ts";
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
export function drawDetails(host: HTMLElement, press: (does: Does) => void): (view: DetailsView | null) => void {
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
  manage.append(unload.element);
  const error = element("p", "rv-local-error");
  error.setAttribute("role", "status");
  const parts = [head, tags, quant, manage, error];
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
    showIf(manage, view.unload !== null);
    showIf(error, view.error !== null);
    text(error, view.error ?? "");
  };
}
