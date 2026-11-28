// Draws the Security section (`#/settings/security`; decisions 615, 616
// and 620) from the owner's approved sketch
// (sketches/settings-secrets-security.html): three cards.
// - Allowed websites (S-3.19): the list in effect with the staged marks,
//   "Add" (checked first with the Gateway's own words, so a bad one is
//   never sent) and "Remove", each staged into the changes bar (S-2.7).
// - The public address (S-3.21): its state, switch, error and address.
//   Locked until the wrong-key slow-down (decision 621): the switch can't
//   turn it on, and the Gateway's reason is shown; turning it off still
//   works when the file has it on.
// - Named keys (S-3.16, E-1.17): the list, "＋ New key" and Revoke (asked
//   first, in red), at once, not staged. A new key is shown once: it lives
//   only in this closure's `shown` and the one element showing it, never
//   in the screen's state, the browser's storage, an address or the
//   console; Done, or leaving the section, forgets it.

import { forget } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import { notify } from "../../core/notices.ts";
import type { Stop } from "../../core/store.ts";
import { changes } from "../../services/changes.ts";
import { CONFIG, type NamedKeyRow, PENDING, type Scope, type Security, type SettingsOutcome, security } from "../../services/security.ts";
import {
  DEFAULT_EXPIRY,
  EXPIRY_CHOICES,
  KEYS_NOTE,
  NAME_NEEDED,
  NOTE,
  NO_KEYS,
  NO_ORIGINS,
  ORIGINS_NOTE,
  ORIGIN_PLACEHOLDER,
  PUBLIC_ADDRESS_LOCKED,
  SCOPE_CHOICES,
  SHOWN_ONCE,
  TUNNEL_NOTE,
  expiresAt,
  keyCells,
  originChip,
  originRows,
  revokeQuestion,
  stateWord,
  tunnelView,
} from "./words.ts";

import "./security.css";

/** What the screen shows; never a key. */
interface View {
  security: Security | null;
  /** The named keys; `null` while reading, `undefined` when they could not be read. */
  keys: NamedKeyRow[] | null | undefined;
  originMessage: string | null;
  tunnelMessage: string | null;
  /** The new key's form is open. */
  form: boolean;
  formMessage: string | null;
  /** The key whose Revoke is being asked. */
  revoking: string | null;
  busy: boolean;
}

/** A staging's outcome, or a website refused here, or turning on refused here (locked, or in the panel; nothing sent). */
type Staging = SettingsOutcome | { readonly kind: "invalid" | "locked" | "panel"; readonly message: string };

/** The words for a staging that did not stage, or `null`. */
function stagingMessage(outcome: Staging): string | null {
  switch (outcome.kind) {
    case "staged":
    case "unchanged":
      return null;
    case "stale":
    case "invalid":
    case "locked":
    case "panel":
      return outcome.message;
    case "refused":
      return outcome.refusal.problems[0]?.message ?? outcome.refusal.message;
    case "failed":
      return "The change was not staged.";
  }
}

function button(className: string, text: string, onClick: () => void, disabled = false): HTMLButtonElement {
  const made = element("button", className, text);
  made.type = "button";
  made.disabled = disabled;
  made.addEventListener("click", onClick);
  return made;
}

function card(title: string, note: string, ...head: HTMLElement[]): HTMLElement {
  const made = element("div", "rv-secu-card");
  const top = element("div", "rv-secu-head");
  top.append(element("span", "rv-secu-ctitle", title), ...head);
  made.append(top, element("p", "rv-secu-cnote", note));
  return made;
}

/** Draws the section into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const place = element("div", "rv-security");
  host.append(place);
  const view: View = { security: null, keys: null, originMessage: null, tunnelMessage: null, form: false, formMessage: null, revoking: null, busy: false };
  /** The new key, shown once; never kept anywhere else. */
  let shown: { readonly name: string; key: string } | null = null;
  let closed = false;

  // The boxes, made once so a redraw never loses what is typed.
  const originInput = element("input", "rv-secu-input rv-secu-origin-in");
  originInput.type = "text";
  originInput.placeholder = ORIGIN_PLACEHOLDER;
  originInput.autocomplete = "off";
  originInput.spellcheck = false;
  originInput.setAttribute("aria-label", "Website to allow");
  originInput.addEventListener("keydown", (event) => {
    if (event.key === "Enter" && !view.busy) {
      event.preventDefault();
      void addOrigin();
    }
  });
  const nameInput = element("input", "rv-secu-input rv-secu-name-in");
  nameInput.type = "text";
  nameInput.id = "rv-secu-name";
  nameInput.maxLength = 64;
  nameInput.autocomplete = "off";
  nameInput.placeholder = "for example: Harness on the desktop";
  const scopeSelect = element("select", "rv-secu-input rv-secu-scope-in");
  scopeSelect.id = "rv-secu-scope";
  for (const [value, label] of SCOPE_CHOICES) {
    const option = element("option", "", label);
    option.value = value;
    scopeSelect.append(option);
  }
  const expirySelect = element("select", "rv-secu-input rv-secu-exp-in");
  expirySelect.id = "rv-secu-exp";
  for (const [label] of EXPIRY_CHOICES) {
    const option = element("option", "", label);
    option.value = label;
    expirySelect.append(option);
  }

  const reloadSecurity = async (fresh = false): Promise<void> => {
    if (fresh) {
      // Not an answer shared from before a staging.
      forget(CONFIG);
      forget(PENDING);
    }
    const read = await security.load();
    if (!closed) {
      view.security = read;
      render();
    }
  };
  const reloadKeys = async (): Promise<void> => {
    const read = await security.listKeys();
    if (!closed) {
      view.keys = read;
      render();
    }
  };

  const staging = async (run: () => Promise<Staging>, slot: "originMessage" | "tunnelMessage"): Promise<boolean> => {
    view.busy = true;
    render();
    const outcome = await run();
    view.busy = false;
    view[slot] = stagingMessage(outcome);
    await reloadSecurity(true);
    return outcome.kind === "staged" || outcome.kind === "unchanged";
  };

  async function addOrigin(): Promise<void> {
    if (await staging(() => security.addOrigin(originInput.value), "originMessage")) {
      originInput.value = "";
      render();
    }
  }

  const createKey = async (): Promise<void> => {
    const name = nameInput.value.trim();
    if (name === "") {
      view.formMessage = NAME_NEEDED;
      render();
      return;
    }
    const days = EXPIRY_CHOICES.find(([label]) => label === expirySelect.value)?.[1] ?? null;
    view.busy = true;
    render();
    const outcome = await security.createKey({ name, scope: scopeSelect.value as Scope, expiresAt: expiresAt(days, new Date()) });
    view.busy = false;
    if (closed) {
      return;
    }
    if (outcome.kind === "created") {
      shown = { name: outcome.row.name, key: outcome.key };
      view.form = false;
      view.formMessage = null;
    } else {
      view.formMessage = outcome.kind === "refused" ? (outcome.refusal.problems[0]?.message ?? outcome.refusal.message) : "The key was not made.";
    }
    await reloadKeys();
  };

  const revoke = async (id: string): Promise<void> => {
    view.busy = true;
    render();
    const outcome = await security.revokeKey(id);
    view.busy = false;
    view.revoking = null;
    if (outcome.kind === "revoked") {
      notify("success", "Key revoked.");
    } else if (outcome.kind === "refused") {
      notify("error", outcome.refusal.message);
    }
    await reloadKeys();
  };

  const originsCard = (read: Security): HTMLElement => {
    const made = card("Allowed websites", ORIGINS_NOTE);
    const list = element("div", "rv-secu-origins");
    const rows = originRows(read);
    for (const row of rows) {
      const line = element("div", `rv-secu-origin${row.mark === null ? "" : ` rv-secu-origin-${row.mark}`}`);
      line.dataset["origin"] = row.origin;
      line.append(element("span", "rv-secu-o", row.origin));
      const chip = originChip(row.mark);
      if (chip !== null) {
        line.append(element("span", "rv-secu-chip rv-secu-chip-staged", chip));
      }
      if (row.mark !== "removed") {
        line.append(button("rv-secu-x", "Remove", () => void staging(() => security.removeOrigin(row.origin), "originMessage"), view.busy));
      }
      list.append(line);
    }
    if (rows.length === 0) {
      list.append(element("div", "rv-secu-none", NO_ORIGINS));
    }
    const add = element("div", "rv-secu-addline");
    add.append(originInput, button("rv-sec-btn", "Add", () => void addOrigin(), view.busy));
    made.append(list, add);
    if (view.originMessage !== null) {
      const message = element("div", "rv-secu-err", view.originMessage);
      message.setAttribute("role", "alert");
      made.append(message);
    }
    return made;
  };

  const tunnelCard = (read: Security): HTMLElement => {
    const shownCard = tunnelView(read.publicAddress, PUBLIC_ADDRESS_LOCKED);
    const state = read.publicAddress.state;
    const toggle = element("button", `rv-secu-switch${shownCard.on ? " rv-secu-on" : ""}`);
    toggle.type = "button";
    toggle.setAttribute("role", "switch");
    toggle.setAttribute("aria-checked", String(shownCard.on));
    toggle.setAttribute("aria-label", "Public address");
    toggle.disabled = shownCard.disabled || view.busy;
    if (shownCard.title !== "") {
      toggle.title = shownCard.title;
    }
    toggle.addEventListener("click", () => void staging(() => security.setPublicAddress(!shownCard.on), "tunnelMessage"));
    const made = card("Public address", TUNNEL_NOTE, element("span", `rv-secu-state rv-secu-state-${state}`, stateWord(state)), toggle);
    made.dataset["card"] = "tunnel";
    if (shownCard.waiting !== null) {
      made.append(element("p", "rv-secu-waiting", shownCard.waiting));
    }
    if (shownCard.locked !== null) {
      made.append(element("div", "rv-secu-locked", shownCard.locked));
    }
    if (shownCard.address !== null) {
      const address = shownCard.address;
      const line = element("div", "rv-secu-addr");
      line.append(element("span", "", address), button("rv-sec-btn2", "Copy", () => void navigator.clipboard?.writeText(address).catch(() => undefined)));
      made.append(line);
    }
    if (shownCard.error !== null) {
      made.append(element("div", "rv-secu-errbox", shownCard.error));
    }
    if (shownCard.warning !== null) {
      made.append(element("div", "rv-secu-warn", shownCard.warning));
    }
    if (shownCard.panel !== null) {
      made.append(element("div", "rv-secu-panel", shownCard.panel));
    }
    if (view.tunnelMessage !== null) {
      const message = element("div", "rv-secu-err", view.tunnelMessage);
      message.setAttribute("role", "alert");
      made.append(message);
    }
    return made;
  };

  const newKeyForm = (): HTMLElement => {
    const form = element("div", "rv-secu-form");
    const label = (text: string, input: HTMLElement): HTMLLabelElement => {
      const made = element("label", "rv-secu-flabel", text);
      made.htmlFor = input.id;
      return made;
    };
    form.append(label("Name (which program it's for)", nameInput), nameInput, label("Power level", scopeSelect), scopeSelect, label("Expires", expirySelect), expirySelect);
    if (view.formMessage !== null) {
      const message = element("div", "rv-secu-err", view.formMessage);
      message.setAttribute("role", "alert");
      form.append(message);
    }
    const buttons = element("div", "rv-secu-btns");
    buttons.append(
      button("rv-sec-btn", "Create key", () => void createKey(), view.busy),
      button("rv-sec-btn2", "Cancel", () => {
        view.form = false;
        view.formMessage = null;
        render();
      }, view.busy),
    );
    form.append(buttons);
    return form;
  };

  const onceBox = (made: { readonly name: string; key: string }): HTMLElement => {
    const box = element("div", "rv-secu-once");
    box.append(element("b", "", `Your new key for "${made.name}"`), element("div", "rv-secu-key", made.key), element("div", "rv-secu-oncenote", SHOWN_ONCE));
    const buttons = element("div", "rv-secu-btns");
    const copy = button("rv-sec-btn", "Copy", () => {
      void navigator.clipboard?.writeText(made.key).then(
        () => {
          copy.textContent = "Copied";
        },
        () => undefined,
      );
    });
    buttons.append(
      copy,
      button("rv-sec-btn2", "Done", () => {
        forgetKey();
        render();
      }),
    );
    box.append(buttons);
    return box;
  };

  const keyTable = (keys: readonly NamedKeyRow[]): HTMLElement => {
    const table = element("table", "rv-secu-keys");
    const head = element("tr", "");
    for (const title of ["Name", "Key", "Power", "Created", "Expires", "Last used", ""]) {
      head.append(element("th", "", title));
    }
    table.append(head);
    for (const row of keys) {
      const cells = keyCells(row);
      const line = element("tr", "rv-secu-keyrow");
      line.dataset["key"] = row.id;
      const scope = element("span", "rv-secu-chip rv-secu-scope", cells.scope);
      scope.title = cells.scopeCode;
      const scopeCell = element("td", "");
      scopeCell.append(scope);
      const expires = element("td", "rv-secu-expires", cells.expires);
      if (cells.expired) {
        expires.append(" ", element("span", "rv-secu-chip rv-secu-expired", "Expired"));
      }
      const act = element("td", "");
      act.append(
        button("rv-sec-danger", "Revoke", () => {
          view.revoking = row.id;
          render();
        }, view.busy),
      );
      line.append(element("td", "rv-secu-kname", cells.name), element("td", "rv-sec-mono", cells.hint), scopeCell, element("td", "", cells.created), expires, element("td", "", cells.lastUsed), act);
      table.append(line);
      if (view.revoking === row.id) {
        const ask = element("tr", "rv-secu-askrow");
        const cell = element("td", "");
        cell.colSpan = 7;
        const confirm = element("div", "rv-secu-confirm", revokeQuestion(row.name));
        confirm.setAttribute("role", "alert");
        const buttons = element("div", "rv-secu-btns");
        buttons.append(
          button("rv-sec-danger rv-secu-dorevoke", "Revoke", () => void revoke(row.id), view.busy),
          button("rv-sec-btn2", "Cancel", () => {
            view.revoking = null;
            render();
          }, view.busy),
        );
        confirm.append(buttons);
        cell.append(confirm);
        ask.append(cell);
        table.append(ask);
      }
    }
    if (keys.length === 0) {
      const line = element("tr", "");
      const cell = element("td", "rv-secu-none", NO_KEYS);
      cell.colSpan = 7;
      line.append(cell);
      table.append(line);
    }
    return table;
  };

  const keysCard = (): HTMLElement => {
    const add = button(
      "rv-sec-btn2 rv-secu-newkey",
      "＋ New key",
      () => {
        nameInput.value = "";
        scopeSelect.value = "read";
        expirySelect.value = DEFAULT_EXPIRY;
        view.form = true;
        view.formMessage = null;
        render();
        nameInput.focus();
      },
      view.form || shown !== null || view.busy,
    );
    const made = card("Named keys", KEYS_NOTE, add);
    made.dataset["card"] = "keys";
    if (view.form) {
      made.append(newKeyForm());
    }
    if (shown !== null) {
      made.append(onceBox(shown));
    }
    if (view.keys === null) {
      made.append(element("p", "rv-secu-none", "Reading the keys…"));
    } else if (view.keys !== undefined) {
      made.append(keyTable(view.keys));
    }
    return made;
  };

  function forgetKey(): void {
    if (shown !== null) {
      shown.key = "";
    }
    shown = null;
  }

  function render(): void {
    if (closed) {
      return;
    }
    const parts: HTMLElement[] = [element("h2", "rv-sec-title", "Security"), element("p", "rv-sec-note", NOTE)];
    const read = view.security;
    if (read === null) {
      parts.push(element("p", "rv-sec-note", "Reading the settings…"));
    } else {
      parts.push(originsCard(read), tunnelCard(read));
    }
    parts.push(keysCard());
    place.replaceChildren(...parts);
  }

  render();
  void reloadSecurity();
  void reloadKeys();
  // The staged marks last until the changes are applied or reverted.
  let dirty: boolean | null = null;
  const unwatch = changes.watch((now) => {
    if (now.known && dirty !== null && dirty !== now.dirty) {
      void reloadSecurity(true);
    }
    if (now.known) {
      dirty = now.dirty;
    }
  });
  return () => {
    closed = true;
    unwatch();
    forgetKey();
    originInput.value = "";
    nameInput.value = "";
    place.replaceChildren();
  };
}
