// Draws the New / Edit panel of the Profiles screen (S-20.22, decision 538)
// as the approved sketch sketches/profiles.html draws it: the name box, its
// message, the tick list of local models numbered in the profile's order,
// the note under it, the amber warning for the profile the Gateway starts
// with, the speech models under the local ones with their roles and the
// tick rule's line (sketches/profiles-speech.html, decision 626), Remove's question in the page's own panel (never the browser's
// boxes, S-20.6), Save, Cancel and "Remove profile". The panel is made once
// each time it opens and changed in place, so the name box keeps its focus
// while typing. Enter in the box saves; there is no form (Workshop's frame
// is sandboxed without forms). Everything is set as text.

import { element } from "../../core/frame.ts";
import type { PanelView } from "./controller.ts";
import { READING, SPEECH_GROUP, SPEECH_GROUP_NOTE, type SpeechTickView } from "./view.ts";

/** What the panel's controls do. */
export interface PanelActs {
  typeName(text: string): void;
  tick(model: string, on: boolean): void;
  save(): void;
  cancel(): void;
  askRemove(): void;
  cancelRemove(): void;
  remove(): void;
}

/** An open panel: its element, and what shows a new view of it. */
export interface Panel {
  readonly element: HTMLElement;
  readonly key: number;
  show(view: PanelView, busy: boolean): void;
}

function button(className: string, words: string, run: () => void): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.addEventListener("click", run);
  return made;
}

/**
 * A tick box. A click the panel takes redraws the list at once; a click it
 * does not take (the speech rule, decision 626) leaves the box in place, and
 * it is set back.
 */
function tickBox(on: boolean, busy: boolean, run: (on: boolean) => void): HTMLInputElement {
  const check = element("input", "rv-profiles-tick-box");
  check.type = "checkbox";
  check.checked = on;
  check.disabled = busy;
  check.addEventListener("change", () => {
    run(check.checked);
    if (check.isConnected) {
      check.checked = on;
    }
  });
  return check;
}

/** One speech model's line: its name and source, and its role in plain words with the file's word beside. */
function speechLine(row: SpeechTickView, busy: boolean, tick: (model: string, on: boolean) => void): HTMLElement {
  const classes = ["rv-profiles-tick", "rv-profiles-speech-tick"];
  if (row.dim) {
    classes.push("rv-dim");
  }
  if (row.first) {
    classes.push("rv-first");
  }
  const line = element("label", classes.join(" "));
  const words = element("span", "rv-profiles-tick-name", row.name);
  if (row.source !== "") {
    words.append(element("small", "rv-profiles-tick-source", row.source));
  }
  const role = element("span", "rv-profiles-role");
  role.append(element("b", "rv-profiles-role-label", row.label), ` ${row.does}`, element("code", "rv-profiles-role-word", row.role));
  line.append(tickBox(row.on, busy, (on) => tick(row.name, on)), words, role);
  return line;
}

/** Makes the panel for `first`. */
export function makePanel(first: PanelView, acts: PanelActs): Panel {
  const panel = element("div", "rv-profiles-panel");
  const title = element("h3", "rv-profiles-panel-title");
  const nameLabel = element("label", "rv-profiles-flabel", "Name");
  const box = element("input", "rv-profiles-name-box");
  box.type = "text";
  box.placeholder = "for example writing";
  box.value = first.name;
  box.setAttribute("aria-label", "Name");
  box.addEventListener("input", () => acts.typeName(box.value));
  box.addEventListener("keydown", (event) => {
    if (event.key === "Enter") {
      event.preventDefault();
      acts.save();
    }
  });
  nameLabel.append(box);
  const error = element("div", "rv-profiles-error");
  error.setAttribute("role", "alert");
  const ticksLabel = element("div", "rv-profiles-flabel rv-profiles-ticks-label", "Models loaded when the Gateway starts with this profile (in this order)");
  const ticks = element("div", "rv-profiles-ticks");
  const hint = element("div", "rv-profiles-speech-hint");
  hint.setAttribute("role", "status");
  const tickNote = element("div", "rv-profiles-ticknote");
  const warning = element("div", "rv-profiles-warn");
  const confirm = element("div", "rv-profiles-confirm");
  const question = element("span", "rv-profiles-question");
  const questionWarning = element("div", "rv-profiles-question-warn");
  const yes = button("rv-profiles-danger rv-profiles-remove-yes", "Remove", acts.remove);
  const no = button("rv-profiles-btn rv-profiles-remove-no", "Cancel", acts.cancelRemove);
  const confirmButtons = element("div", "rv-profiles-confirm-btns");
  confirmButtons.append(yes, no);
  confirm.append(question, questionWarning, confirmButtons);
  const save = button("rv-profiles-activate rv-profiles-save", "Save", acts.save);
  const cancel = button("rv-profiles-btn rv-profiles-cancel", "Cancel", acts.cancel);
  const remove = button("rv-profiles-danger rv-profiles-remove", "Remove profile", acts.askRemove);
  const buttons = element("div", "rv-profiles-panel-btns");
  buttons.append(save, cancel, element("span", "rv-profiles-grow"), remove);
  panel.append(title, nameLabel, error, ticksLabel, ticks, hint, tickNote, warning, confirm, buttons);

  let drawnTicks = "";
  return {
    element: panel,
    key: first.key,
    show(view, busy) {
      title.textContent = view.title;
      error.textContent = view.error ?? "";
      error.hidden = view.error === null;
      hint.textContent = view.hint?.text ?? "";
      hint.hidden = view.hint === null;
      hint.classList.toggle("rv-stop", view.hint?.kind === "stop");
      tickNote.textContent = view.tickNote;
      warning.textContent = view.warning ?? "";
      warning.hidden = view.warning === null;
      question.textContent = view.question ?? "";
      questionWarning.textContent = view.questionWarning ?? "";
      questionWarning.hidden = view.questionWarning === null;
      confirm.hidden = view.question === null;
      remove.hidden = !view.canRemove;
      for (const control of [save, remove, yes]) {
        control.disabled = busy;
      }
      save.disabled = busy || view.reading;
      const tickText = JSON.stringify([view.ticks, view.speech, busy, view.reading]);
      if (tickText !== drawnTicks) {
        drawnTicks = tickText;
        ticks.replaceChildren(
          ...view.ticks.map((tick) => {
            const line = element("label", "rv-profiles-tick");
            const check = tickBox(tick.order !== null, busy, (on) => acts.tick(tick.name, on));
            const words = element("span", "rv-profiles-tick-name", tick.name);
            if (tick.source !== "") {
              words.append(element("small", "rv-profiles-tick-source", tick.source));
            }
            line.append(check, words, element("span", "rv-profiles-tick-order", tick.order === null ? "" : `${tick.order}.`));
            return line;
          }),
        );
        if (view.reading) {
          ticks.append(element("div", "rv-profiles-tick-none rv-profiles-reading", READING));
        } else if (view.ticks.length === 0) {
          ticks.append(element("div", "rv-profiles-tick-none", "No local models yet."));
        }
        if (view.speech.length > 0) {
          const group = element("div", "rv-profiles-sgroup");
          const heading = element("div", "rv-profiles-tgroup", SPEECH_GROUP);
          heading.append(element("span", "rv-profiles-tgroup-note", SPEECH_GROUP_NOTE));
          group.append(heading, ...view.speech.map((row) => speechLine(row, busy, acts.tick)));
          ticks.append(group);
        }
      }
    },
  };
}
