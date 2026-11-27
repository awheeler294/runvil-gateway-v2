// Draws the changes bar (S-20.21) as the owner's approved sketch does
// (sketches/changes-not-applied-bar.html): the orange bar with its dot, its
// words and count, "Applying…", Review, Apply and Revert; Revert's question
// under it; the review's rows, its problem line with Revert, and the
// restart line. A failed Apply's problem links to the Gateway's log in a
// browser (decision 538; not inside Workshop's panel, whose calls cannot
// read logs, S-21.2). Everything from the Gateway is set as text.

import { element } from "../../core/frame.ts";
import { clearNotices, setRestart } from "../../core/notices.ts";
import type { Context } from "../../core/registry.ts";
import type { Stop } from "../../core/store.ts";
import { changes } from "../../services/changes.ts";
import { linkWords, openLog } from "../../services/log-links.ts";
import { APPLYING, BAR_TITLE, type BarView, type Press, type ReviewView, openBar } from "./controller.ts";

import "./bar.css";

/** What the bar's controls do. */
type Act = (press: Press) => void;

/** A button with its class, words, action and `focus` name (so the keyboard's focus can be given back). */
function button(className: string, words: string, focus: string, act: () => void, disabled = false): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.disabled = disabled;
  made.dataset["focus"] = focus;
  made.addEventListener("click", act);
  return made;
}

/** One line of the review: the cells as `role` (`columnheader` or `cell`). */
function line(className: string, role: string, cells: readonly [string, string][]): HTMLElement {
  const made = element("div", className);
  made.setAttribute("role", "row");
  for (const [cellClass, words] of cells) {
    const cell = element("span", cellClass, words);
    cell.setAttribute("role", role);
    made.append(cell);
  }
  return made;
}

/** The open review; `links`: a failed Apply links to the Gateway's log. */
function reviewBox(review: ReviewView, busy: boolean, act: Act, links: boolean): HTMLElement {
  const box = element("div", "rv-review");
  if (review.problem !== null) {
    const problem = element("div", "rv-review-problem");
    problem.setAttribute("role", "alert");
    problem.append(element("span", "rv-review-problem-text", review.problem));
    if (links && review.problemLog) {
      const target = { kind: "gateway" } as const;
      problem.append(button("rv-review-log", `${linkWords(target)} →`, "problem-log", () => openLog(target)));
    }
    problem.append(button("rv-review-revert rv-cbar-danger", "Revert", "problem-revert", () => act({ does: "revert" }), busy));
    box.append(problem);
  }
  const table = element("div", "rv-review-table");
  table.setAttribute("role", "table");
  table.setAttribute("aria-label", "Changes not applied");
  table.append(
    line("rv-review-head", "columnheader", [
      ["rv-review-h", "Setting"],
      ["rv-review-h", "Now"],
      ["rv-review-h", "After"],
      ["rv-review-h", "Takes effect"],
    ]),
  );
  for (const row of review.rows) {
    const shown = line("rv-review-row", "cell", [
      ["rv-review-path", row.path],
      [`rv-review-now${row.secret ? " rv-review-key" : ""}`, row.now],
      [`rv-review-after${row.secret ? " rv-review-key" : ""}`, row.after],
      [`rv-review-when${row.restart ? " rv-review-restart" : ""}`, row.when],
    ]);
    table.append(shown);
  }
  box.append(table);
  if (review.restartLine !== null) {
    box.append(element("div", "rv-review-foot", review.restartLine));
  }
  return box;
}

/** The whole bar for `view`; empty while nothing is staged. */
function barParts(view: BarView, act: Act, links: boolean): HTMLElement[] {
  if (!view.shown) {
    return [];
  }
  const bar = element("div", "rv-cbar");
  bar.setAttribute("role", "region");
  bar.setAttribute("aria-label", BAR_TITLE);
  const dot = element("span", "rv-cbar-dot");
  dot.setAttribute("aria-hidden", "true");
  const words = element("div", "rv-cbar-text");
  words.append(element("b", "rv-cbar-title", BAR_TITLE));
  if (view.count !== null) {
    words.append(" ", element("span", "rv-cbar-count", view.count));
  }
  const actions = element("div", "rv-cbar-actions");
  if (view.applying) {
    const spin = element("span", "rv-cbar-spin");
    spin.setAttribute("aria-hidden", "true");
    const applying = element("span", "rv-cbar-applying", APPLYING);
    applying.setAttribute("role", "status");
    actions.append(spin, applying);
  }
  actions.append(
    button("rv-cbar-review rv-cbar-btn2", view.reviewButton, "review", () => act({ does: "review" }), view.busy),
    button("rv-cbar-apply rv-cbar-btn", "Apply", "apply", () => act({ does: "apply" }), view.busy),
    button("rv-cbar-revert rv-cbar-btn2", "Revert", "revert", () => act({ does: "revert" }), view.busy),
  );
  bar.append(dot, words, actions);
  const drawn: HTMLElement[] = [bar];
  if (view.question !== null) {
    const ask = element("div", "rv-cbar-confirm");
    const buttons = element("div", "rv-cbar-confirm-actions");
    buttons.append(
      button("rv-cbar-yes rv-cbar-danger", "Revert", "yes", () => act({ does: "yes" })),
      button("rv-cbar-no rv-cbar-btn2", "Cancel", "no", () => act({ does: "no" })),
    );
    ask.append(element("span", "rv-cbar-question", view.question), buttons);
    drawn.push(ask);
  }
  if (view.review !== null) {
    drawn.push(reviewBox(view.review, view.busy, act, links));
  }
  return drawn;
}

/** The `data-focus` name of the control in `place` that has the focus, if any. */
function focused(place: HTMLElement): string | undefined {
  const now = document.activeElement;
  return now instanceof HTMLElement && place.contains(now) ? now.dataset["focus"] : undefined;
}

/** Draws the bar into `host`; gives what closes it. */
export function draw(host: HTMLElement, context: Context): Stop {
  const place = element("div", "rv-cbar-wrap");
  place.hidden = true;
  host.append(place);
  // The control to give the focus back to: kept while a control waits
  // (disabled, so the focus left it), dropped once the focus is elsewhere.
  let wanted: string | undefined;
  const show = (view: BarView): void => {
    const now = document.activeElement;
    if (now !== null && now !== document.body && !place.contains(now)) {
      wanted = undefined;
    } else {
      wanted = focused(place) ?? wanted;
    }
    place.replaceChildren(...barParts(view, (press) => void bar.press(press), context.mode === "browser"));
    place.hidden = !view.shown;
    const again = wanted === undefined ? null : place.querySelector<HTMLElement>(`[data-focus="${CSS.escape(wanted)}"]`);
    if (again !== null && !(again as HTMLButtonElement).disabled) {
      again.focus();
    }
  };
  const bar = openBar({ store: changes, restart: setRestart, clearNotices }, show);
  return () => bar.stop();
}
