// Draws the API Keys section (`#/settings/api-keys`, S-20.23; Secrets until
// decision 624) from the
// owner's approved sketch (sketches/settings-secrets-security.html,
// decision 620): one row per connection, the Hugging Face token and the
// web search key, each with its mark, name, hint (or the models it serves),
// chip and "＋ Add key" or "Replace"; "＋ Add a key" lists the rows without
// a key; below, read only, the `.env` file's variables.
//
// A typed key (S-20.29): the box is a text box whose characters are masked,
// with autofill and spelling help off (decision 483: no password field,
// which could wake Chrome's password manager), made once and moved into
// each redraw so a redraw never loses or shows it. Its value is read only
// at Save, handed straight to the Secrets service, which puts it only into
// the body of the staging call; the box is emptied as soon as the answer
// comes (kept only after a 412, S-20.21, as on Remote), on Cancel and when
// the section closes. Nothing here keeps it: not the screen's state, the
// browser's storage, an address or the console. A blank key or `***` is refused here, with nothing sent. Saving
// stages (S-20.21): the changes bar counts it, and the row shows "Waiting
// for Apply" until the bar is clear. A refusal is shown under the open box
// (decision 455), as text.

import { element } from "../../core/frame.ts";
import { markElement } from "../../core/mark.ts";
import { notify } from "../../core/notices.ts";
import { makeCleanup } from "../../core/cleanup.ts";
import type { Stop } from "../../core/store.ts";
import { changes } from "../../services/changes.ts";
import { type SaveOutcome, type SecretRow, type Secrets, secrets, withoutKey } from "../../services/secrets.ts";
import { ALL_SET, BOX_HINT, EMPTY, HF_SAVED_KEPT, NOTE, TITLE, boxLabel, chip, markLetters, offer, rowKey, rowName, subline } from "./words.ts";

import "./secrets.css";

/** What the screen shows besides the rows; never a typed key. */
interface View {
  secrets: Secrets | null;
  /** The row whose box is open. */
  open: string | null;
  /** Under the open box: a refusal or a stale read, as text. */
  boxMessage: string | null;
  picker: boolean;
  /** Rows staged from this screen since the bar was last clear. */
  staged: Set<string>;
  busy: boolean;
}

/** The message for a save's outcome, or `null` once staged. */
function outcomeMessage(outcome: SaveOutcome): string | null {
  switch (outcome.kind) {
    case "staged":
    case "unchanged":
      return null;
    case "empty":
      return EMPTY;
    case "stale":
      return outcome.message;
    case "refused":
      return outcome.refusal.message;
    case "failed":
      return "The key was not saved.";
  }
}

/** Draws the section into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const place = element("div", "rv-secrets");
  host.append(place);
  const view: View = { secrets: null, open: null, boxMessage: null, picker: false, staged: new Set(), busy: false };
  let closed = false;
  // The one key box, made once (decision 483).
  const input = element("input", "rv-sec-box");
  input.type = "text";
  input.id = "rv-sec-key";
  input.autocomplete = "off";
  input.spellcheck = false;
  input.placeholder = "Paste the key";
  input.setAttribute("autocapitalize", "off");
  input.setAttribute("autocorrect", "off");
  input.addEventListener("keydown", (event) => {
    const row = openRow();
    if (event.key === "Enter" && !view.busy && row !== undefined) {
      event.preventDefault();
      void save(row);
    }
  });
  const openRow = (): SecretRow | undefined => view.secrets?.rows.find((row) => rowKey(row) === view.open);

  const reload = async (): Promise<void> => {
    const read = await secrets.load();
    if (!closed) {
      view.secrets = read;
      render();
    }
  };

  /** Saves the key typed for `row`, emptying the box once the answer comes (kept after a 412). */
  const save = async (row: SecretRow): Promise<void> => {
    view.busy = true;
    render();
    let outcome: SaveOutcome = { kind: "failed" };
    try {
      outcome = await secrets.saveKey(row, input.value, view.secrets?.hfRevision ?? null);
    } finally {
      if (outcome.kind !== "stale") {
        input.value = "";
      }
      view.busy = false;
    }
    view.boxMessage = outcomeMessage(outcome);
    if (outcome.kind === "staged") {
      view.staged.add(rowKey(row));
      view.open = null;
      view.picker = false;
    }
    if (outcome.kind === "staged" || outcome.kind === "stale") {
      await reload();
      return;
    }
    render();
  };

  const removeHf = async (): Promise<void> => {
    view.busy = true;
    const outcome = await secrets.removeHfToken(view.secrets?.hfRevision ?? null);
    view.busy = false;
    if (outcome.kind === "staged") {
      view.staged.add("hf:hf");
    } else if (outcome.kind === "refused" || outcome.kind === "stale") {
      // No box is open: a red notice (decision 455).
      notify("error", outcome.kind === "refused" ? outcome.refusal.message : outcome.message);
    }
    await reload();
  };

  const openBox = (row: SecretRow): void => {
    if (view.open !== rowKey(row)) {
      input.value = "";
    }
    view.open = rowKey(row);
    view.boxMessage = null;
    render();
    input.focus();
  };

  const keyBox = (row: SecretRow): HTMLElement => {
    const box = element("div", "rv-sec-keybox");
    const label = element("label", "rv-sec-flabel", boxLabel(row));
    label.htmlFor = input.id;
    box.append(label, input);
    if (view.boxMessage !== null) {
      const message = element("div", "rv-sec-ferr", view.boxMessage);
      message.setAttribute("role", "alert");
      box.append(message);
    }
    box.append(element("div", "rv-sec-fhint", BOX_HINT));
    const buttons = element("div", "rv-sec-ebtns");
    const saveButton = element("button", "rv-sec-btn", "Save");
    saveButton.type = "button";
    saveButton.disabled = view.busy;
    saveButton.addEventListener("click", () => void save(row));
    const cancel = element("button", "rv-sec-btn2", "Cancel");
    cancel.type = "button";
    cancel.disabled = view.busy;
    cancel.addEventListener("click", () => {
      input.value = "";
      view.open = null;
      view.boxMessage = null;
      render();
    });
    buttons.append(saveButton, cancel);
    box.append(buttons);
    return box;
  };

  const removeButton = (): HTMLButtonElement => {
    const button = element("button", "rv-sec-danger", "Remove");
    button.type = "button";
    button.disabled = view.busy;
    button.addEventListener("click", () => void removeHf());
    return button;
  };

  const rowElement = (row: SecretRow): HTMLElement => {
    const key = rowKey(row);
    const item = element("div", "rv-sec-row");
    item.dataset["row"] = key;
    const info = element("div", "rv-sec-info");
    info.append(element("div", "rv-sec-name", rowName(row)));
    const under = subline(row);
    if (under.text !== "") {
      info.append(element("div", under.mono ? "rv-sec-sub rv-sec-mono" : "rv-sec-sub", under.text));
    }
    const actions = element("div", "rv-sec-actions");
    const shown = chip(row, view.staged.has(key));
    actions.append(element("span", `rv-sec-chip rv-sec-chip-${shown.tone}`, shown.text));
    const offered = offer(row);
    if (offered.kind === "note") {
      actions.append(element("span", "rv-sec-envnote", offered.text));
    } else {
      const button = element("button", offered.label === "Replace" ? "rv-sec-btn2" : "rv-sec-btn", offered.label);
      button.type = "button";
      button.addEventListener("click", () => openBox(row));
      actions.append(button);
      if (offered.remove && !view.staged.has(key)) {
        actions.append(removeButton());
      }
    }
    item.append(markElement({ kind: "letters", text: markLetters(row) }, "rv-prov-mark", 20), info, actions);
    if (row.savedKept) {
      const kept = element("div", "rv-sec-kept", HF_SAVED_KEPT);
      kept.append(removeButton());
      item.append(kept);
    }
    if (view.open === key) {
      item.append(keyBox(row));
    }
    return item;
  };

  const envTable = (read: Secrets): HTMLElement => {
    const table = element("table", "rv-sec-env");
    const head = element("tr", "");
    for (const title of ["Name", "Set", "Hint", "Used by"]) {
      head.append(element("th", "", title));
    }
    table.append(head);
    for (const variable of read.variables) {
      const line = element("tr", "");
      line.append(
        element("td", "rv-sec-mono rv-sec-envname", variable.name),
        element("td", "", variable.set ? "Yes" : "No"),
        element("td", "rv-sec-mono", variable.hint ?? "—"),
        element("td", "rv-sec-mono", variable.usedBy.length === 0 ? "Nothing" : variable.usedBy.join(", ")),
      );
      table.append(line);
    }
    return table;
  };

  function render(): void {
    if (closed) {
      return;
    }
    const read = view.secrets;
    const parts: HTMLElement[] = [element("h2", "rv-sec-title", TITLE), element("p", "rv-sec-note", NOTE)];
    const add = element("button", "rv-sec-btn2 rv-sec-add", "＋ Add a key");
    add.type = "button";
    add.setAttribute("aria-expanded", String(view.picker));
    add.addEventListener("click", () => {
      view.picker = !view.picker;
      render();
    });
    parts.push(add);
    if (read === null) {
      parts.push(element("p", "rv-sec-note", "Reading the keys…"));
      place.replaceChildren(...parts);
      return;
    }
    if (view.picker) {
      const picker = element("div", "rv-sec-picker");
      const missing = withoutKey(read.rows).filter((row) => !view.staged.has(rowKey(row)));
      if (missing.length === 0) {
        picker.append(element("div", "rv-sec-pick rv-sec-pick-none", ALL_SET));
      }
      for (const row of missing) {
        const pick = element("button", "rv-sec-pick", rowName(row));
        pick.type = "button";
        pick.addEventListener("click", () => openBox(row));
        picker.append(pick);
      }
      parts.push(picker);
    }
    const rows = element("div", "rv-sec-rows");
    rows.append(...read.rows.map(rowElement));
    parts.push(rows);
    if (read.variables.length > 0) {
      parts.push(element("h3", "rv-sec-subtitle", "The .env file (read only)"), envTable(read));
    }
    place.replaceChildren(...parts);
  }

  render();
  void reload();
  // "Waiting for Apply" lasts until the changes are applied or reverted.
  const cleanup = makeCleanup();
  cleanup.watch(changes, (now) => {
    if (now.known && !now.dirty && view.staged.size > 0) {
      view.staged.clear();
      void reload();
    }
  });
  return () => {
    closed = true;
    cleanup.run();
    input.value = "";
  };
}
