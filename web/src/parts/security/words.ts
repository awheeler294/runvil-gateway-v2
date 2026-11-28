// The Security section's words and what it shows (decisions 615, 616 and
// 620; the owner's approved sketch sketches/settings-secrets-security.html):
// the allowed websites with their staged marks, the public address's card
// (locked until the wrong-key slow-down, decision 621) and the named keys'
// columns. Pure, so the unit tests read them without a page.

import type { NamedKeyRow, PublicAddress, Scope, Security, TunnelState } from "../../services/security.ts";
import { LOCKED_REASON, PUBLIC_ADDRESS_LOCKED, TURN_ON_IN_BROWSER } from "../../services/security.ts";

export type { NamedKeyRow, PublicAddress, Scope, Security };
export { LOCKED_REASON, PUBLIC_ADDRESS_LOCKED, TURN_ON_IN_BROWSER };

/** The note under the title. */
export const NOTE =
  "Who besides this computer may reach the Gateway, and with which keys. Trusting programs on this computer and the home network stay under Gateway.";

// ---- Allowed websites ----

export const ORIGINS_NOTE =
  "Web apps at another address that may call the Gateway from a browser. They must always send a key; this computer's sign-in never applies to them. Changes take effect at Apply.";

/** Shown when no website is listed. */
export const NO_ORIGINS = "None: only this computer's own pages may call the Gateway from a browser.";

export const ORIGIN_PLACEHOLDER = "https://app.example.com or http://localhost:5173";

/** A website as listed: in effect, added (staged) or removed (staged). */
export interface OriginRow {
  readonly origin: string;
  readonly mark: "added" | "removed" | null;
}

/** The websites to list: those in effect (marked when the staged list drops them), then those the staged list adds. */
export function originRows(security: Pick<Security, "origins" | "stagedOrigins">): OriginRow[] {
  const staged = security.stagedOrigins;
  const rows: OriginRow[] = security.origins.map((origin) => ({
    origin,
    mark: staged !== null && !staged.includes(origin) ? "removed" : null,
  }));
  for (const origin of staged ?? []) {
    if (!security.origins.includes(origin)) {
      rows.push({ origin, mark: "added" });
    }
  }
  return rows;
}

/** A website's chip. */
export function originChip(mark: OriginRow["mark"]): string | null {
  return mark === "added" ? "Added, waiting for Apply" : mark === "removed" ? "Removed, waiting for Apply" : null;
}

// ---- The public address ----

export const TUNNEL_NOTE =
  "A temporary address on the internet (through Cloudflare's free tunnel), so your models can be reached from anywhere. Off unless you turn it on. Every request through it needs an API key; this computer's sign-in never applies there.";

/** The sketch's warning, kept for when the lock is lifted (not shown while locked). */
export const TUNNEL_WARNING =
  "Anyone who has this address and one of your keys can use your models and change your settings. The address changes each time the tunnel starts. The first time, the Gateway downloads Cloudflare's program (about 30 MB).";

/** The state's word. */
export function stateWord(state: TunnelState): string {
  switch (state) {
    case "starting":
      return "Starting…";
    case "running":
      return "Running";
    case "failed":
      return "Failed";
    case "off":
      return "Off";
  }
}

/** What the public address's card shows. */
export interface TunnelView {
  /** The switch: on as staged, else as in effect. */
  readonly on: boolean;
  /** Whether the switch can't be clicked: off, and it can't be turned on here. */
  readonly disabled: boolean;
  /** The switch's tooltip. */
  readonly title: string;
  /** "Waiting for Apply: ..." while a change is staged. */
  readonly waiting: string | null;
  /** The reason it can't be turned on (locked), shown in the card. */
  readonly locked: string | null;
  /** The error while failed. */
  readonly error: string | null;
  /** The address while running. */
  readonly address: string | null;
  /** The warning, or `null`. */
  readonly warning: string | null;
  /** Workshop's panel line, or `null`. */
  readonly panel: string | null;
}

/** The card for `address`, with the public address `locked` or not. */
export function tunnelView(address: PublicAddress, locked: boolean): TunnelView {
  const on = address.staged ?? address.on;
  const cannot = locked || !address.canTurnOn;
  const disabled = !on && cannot;
  const title = !disabled ? "" : locked ? LOCKED_REASON : TURN_ON_IN_BROWSER;
  return {
    on,
    disabled,
    title,
    waiting: address.staged !== null && address.staged !== address.on ? `Waiting for Apply: ${address.staged ? "turn on" : "turn off"}.` : null,
    locked: locked && address.error !== LOCKED_REASON ? LOCKED_REASON : null,
    error: address.error,
    address: address.address,
    warning: !locked && (on || address.state !== "off") ? TUNNEL_WARNING : null,
    panel: !locked && !address.canTurnOn ? TURN_ON_IN_BROWSER : null,
  };
}

// ---- Named keys ----

export const KEYS_NOTE =
  "Give each program its own key, with a power level and an expiry date. Revoking one leaves the others working. The Gateway's own key (the one Workshop uses) is not listed here and can't be revoked.";

/** Under the new key, shown once. */
export const SHOWN_ONCE = "Copy it now and give it to the program. You won't see it again.";

/** When the list has no key. */
export const NO_KEYS = "No named keys yet.";

/** A Create with no name: nothing is sent. */
export const NAME_NEEDED = "Give the key a name (1 to 64 characters).";

/** A scope's words (decision 620). */
export function scopeWord(scope: Scope): string {
  switch (scope) {
    case "read":
      return "Read only";
    case "stage":
      return "Stage changes";
    case "admin":
      return "Full control";
  }
}

/** The scopes offered, with what each allows. */
export const SCOPE_CHOICES: readonly (readonly [Scope, string])[] = [
  ["read", "Read only (read): look, chat, no changes"],
  ["stage", "Stage changes (stage): propose settings, never apply them or add keys"],
  ["admin", "Full control (admin): everything you can do"],
];

/** The expiries offered, in days (`null`: never); 90 days is picked first. */
export const EXPIRY_CHOICES: readonly (readonly [string, number | null])[] = [
  ["Never", null],
  ["In 30 days", 30],
  ["In 90 days", 90],
  ["In 1 year", 365],
];

/** The expiry picked first. */
export const DEFAULT_EXPIRY = "In 90 days";

/** The expiry time for `days` after `now` (RFC 3339, whole seconds), or `null` for never. */
export function expiresAt(days: number | null, now: Date): string | null {
  if (days === null) {
    return null;
  }
  return new Date(now.getTime() + days * 86_400_000).toISOString().replace(/\.\d{3}Z$/, "Z");
}

/** The confirm's words before revoking `name`. */
export function revokeQuestion(name: string): string {
  return `Revoke "${name}"? Any program using it stops working at once. This can't be undone; you can make a new key.`;
}

const two = (value: number): string => String(value).padStart(2, "0");

/** `text` (an RFC 3339 time) as this computer's local date and time, `YYYY-MM-DD HH:MM`; `withTime` false: the date only. Anything else as given. */
export function when(text: string, withTime = true): string {
  const time = new Date(text);
  if (text === "" || Number.isNaN(time.getTime())) {
    return text;
  }
  const day = `${time.getFullYear()}-${two(time.getMonth() + 1)}-${two(time.getDate())}`;
  return withTime ? `${day} ${two(time.getHours())}:${two(time.getMinutes())}` : day;
}

/** A key's row as the table shows it. */
export interface KeyCells {
  readonly name: string;
  readonly hint: string;
  readonly scope: string;
  /** The tooltip: the scope's code name. */
  readonly scopeCode: Scope;
  readonly created: string;
  readonly expires: string;
  readonly expired: boolean;
  readonly lastUsed: string;
}

/** The cells for `row`. */
export function keyCells(row: NamedKeyRow): KeyCells {
  return {
    name: row.name,
    hint: row.hint,
    scope: scopeWord(row.scope),
    scopeCode: row.scope,
    created: when(row.createdAt),
    expires: row.expiresAt === null ? "Never" : when(row.expiresAt, false),
    expired: row.expired,
    lastUsed: row.lastUsedAt === null ? "Never" : when(row.lastUsedAt),
  };
}
