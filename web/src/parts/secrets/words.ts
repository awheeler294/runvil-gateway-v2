// The Secrets section's words (S-20.23, the owner's approved sketch
// sketches/settings-secrets-security.html, decision 620): each row's name,
// mark letters, the line under its name, its chip and what it offers.
// Pure, so the unit tests read them without a page.

import type { SecretRow } from "../../services/secrets.ts";

export type { SecretRow };

/** The screen's name, in the Settings side list and as its heading (the owner's decision 624; S-20.23 calls it Secrets). */
export const TITLE = "API Keys";

/** The note above the rows (S-20.23, the owner's words). */
export const NOTE = "API keys for online providers and services. The Gateway keeps them encrypted and never shows them again.";

/** Under the hidden-text box. */
export const BOX_HINT = "The key goes straight to the Gateway, which keeps it encrypted. This page never shows it again.";

/** A Save with nothing typed, or `***`: nothing is sent. */
export const EMPTY = "Type or paste the key first.";

/** Under the "＋ Add a key" list when every row has a key. */
export const ALL_SET = "Every row has a key.";

/** `HF_TOKEN` decides the Hugging Face token (S-20.23). */
export const HF_BY_ENVIRONMENT = "Set by the environment variable HF_TOKEN";

/** A token saved from the page is kept while `HF_TOKEN` decides (S-20.23). */
export const HF_SAVED_KEPT = "A saved token is kept but not used while HF_TOKEN is set";

/** The row's name. */
export function rowName(row: Pick<SecretRow, "kind" | "id">): string {
  switch (row.kind) {
    case "connection":
      return row.id;
    case "hf":
      return "Hugging Face token";
    case "web_search":
      return "Web search key";
  }
}

/** The line under the name: the key's hint, else the models it serves; `mono` for a hint. */
export function subline(row: SecretRow): { readonly text: string; readonly mono: boolean } {
  if (row.hint !== null) {
    return { text: row.hint, mono: true };
  }
  if (row.kind === "connection") {
    return { text: `Serves ${row.models.length === 0 ? "nothing yet" : row.models.join(", ")}`, mono: false };
  }
  return { text: "", mono: false };
}

/** The chip: "Waiting for Apply" once staged from this screen, else S-20.23's. */
export function chip(row: SecretRow, staged: boolean): { readonly text: string; readonly tone: "staged" | "set" | "again" | "none" } {
  if (staged) {
    return { text: "Waiting for Apply", tone: "staged" };
  }
  switch (row.status) {
    case "set":
      return { text: "Key set", tone: "set" };
    case "reenter":
      return { text: "Enter again", tone: "again" };
    case "missing":
      return { text: "No key", tone: "none" };
  }
}

/** What the row offers beside its chip (S-20.23). */
export type Offer =
  /** A note in place of a button: the key is changed outside the page. */
  | { readonly kind: "note"; readonly text: string }
  /** "＋ Add key" or "Replace", and "Remove" for a saved Hugging Face token. */
  | { readonly kind: "buttons"; readonly label: "＋ Add key" | "Replace"; readonly remove: boolean };

/** What `row` offers. */
export function offer(row: SecretRow): Offer {
  if (row.byEnvironment || row.offer === null) {
    return { kind: "note", text: HF_BY_ENVIRONMENT };
  }
  if (row.variable !== null) {
    return { kind: "note", text: `From the environment variable ${row.variable}` };
  }
  return {
    kind: "buttons",
    label: row.offer === "add" ? "＋ Add key" : "Replace",
    remove: row.kind === "hf" && row.status !== "missing",
  };
}

/** The label above the hidden-text box. */
export function boxLabel(row: SecretRow): string {
  return `${row.status === "missing" ? "New key" : "Replacement key"} for ${rowName(row)}`;
}

/** The mark's two letters. */
export function markLetters(row: Pick<SecretRow, "kind" | "id">): string {
  if (row.kind === "hf") {
    return "HF";
  }
  if (row.kind === "web_search") {
    return "WS";
  }
  return (row.id.match(/[\p{L}\p{N}]/gu) ?? []).slice(0, 2).join("").toUpperCase();
}

/** Where a row's key comes from, as its `data-row` names it. */
export function rowKey(row: Pick<SecretRow, "kind" | "id">): string {
  return `${row.kind}:${row.id}`;
}
