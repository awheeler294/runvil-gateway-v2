// The Security screen's parts behind the scenes (decisions 615 and 616; the
// screen waits for the owner's OK on the sketch):
// - Allowed websites (`[server] cors_origins`, S-3.19): the list in effect
//   (`GET /admin/config`'s `settings`) and the staged one (`GET
//   /admin/config-pending`'s `config`), adding and removing one staged
//   through `PUT /admin/config` (S-2.7, the settings stager). An origin is
//   checked here as the Gateway checks it, with its words (S-3.19), so a
//   bad one is never sent.
// - The public address (`[server] public_tunnel`, S-3.21): on or off in
//   effect and staged, its `state`, `address` and `error`, and turning it
//   on or off staged the same way. Only the owner's page in a browser can
//   turn it on: in Workshop's panel it is refused here with S-20.25's
//   words and nothing is sent (the Gateway's 403 `sign_in_required` is
//   the second guard, given back as a refusal); turning it off works.
// - Named keys (S-3.16, E-1.17): the list, making one and revoking one, at
//   once (not staged). A new key is handed to the caller once, in the
//   create's outcome: this file keeps nothing of it (S-20.29).

import type { Answer } from "../core/bridge.ts";
import type { PathOf } from "../core/api.ts";
import { forget, get, pageMode, report, send } from "../core/api.ts";
import type { Mode } from "../core/registry.ts";
import { at, filled, list, objectOf, text } from "./fields.ts";
import { type Refusal, jsonBody, readRefusal } from "./refusals.ts";
import { type Change, type KeyPath, type SettingsOutcome, settings } from "./stage-settings.ts";

export type { Answer, Refusal, SettingsOutcome };

/** The routes (S-2.6, S-2.8, S-3.16). */
export const CONFIG = "/admin/config";
export const PENDING = "/admin/config-pending";
export const API_KEYS = "/admin/api-keys";

/** The routes read. */
export type SecurityRoute = typeof CONFIG | typeof PENDING | typeof API_KEYS;

/** The settings (S-2.6) and their places in the settings document. */
export const ORIGINS = "server.cors_origins";
export const TUNNEL = "server.public_tunnel";
const ORIGINS_PATH: KeyPath = ["server", "cors_origins"];
const TUNNEL_PATH: KeyPath = ["server", "public_tunnel"];

// ---- Allowed websites ----

/**
 * Whether `text` is a website origin as the Gateway reads one (S-3.19):
 * `http://` or `https://`, a host name or address (letters, digits, `-`,
 * `.`, or an address in `[` `]`), an optional port from 1 to 65535, and
 * nothing after it.
 */
export function isOrigin(text: string): boolean {
  const rest = text.startsWith("http://") ? text.slice(7) : text.startsWith("https://") ? text.slice(8) : undefined;
  if (rest === undefined) {
    return false;
  }
  const colon = rest.lastIndexOf(":");
  const split = colon >= 0 && !rest.endsWith("]");
  const host = split ? rest.slice(0, colon) : rest;
  const port = split ? rest.slice(colon + 1) : null;
  const bracketed = host.startsWith("[") && host.endsWith("]");
  const hostOk = host !== "" && (bracketed || !/[[\]:]/.test(host)) && /^[A-Za-z0-9\-.[\]:]+$/.test(host);
  const portOk = port === null || (/^\+?[0-9]+$/.test(port) && Number(port) > 0 && Number(port) <= 65_535);
  return hostOk && portOk;
}

/** The Gateway's problem for `text` (S-3.19), word for word; `null` when it is an origin. */
export function originProblem(text: string): string | null {
  return isOrigin(text)
    ? null
    : `server.cors_origins: "${text}" is not a website origin (scheme://host[:port], no path; "*" is not allowed)`;
}

/** The texts of a list. */
function texts(value: unknown): string[] {
  return list(value).filter((one) => typeof one === "string");
}

// ---- What the screen shows ----

/** The public address's state (S-3.21): anything else reads `off`. */
export type TunnelState = "off" | "starting" | "running" | "failed";

/** The public address (S-3.21). */
export interface PublicAddress {
  /** On in effect. */
  readonly on: boolean;
  /** On or off in the staged edit, or `null` when nothing is staged. */
  readonly staged: boolean | null;
  readonly state: TunnelState;
  /** The public address while `running`. */
  readonly address: string | null;
  /** The reason while `failed`, or why it was not started while locked (`off`, decision 621). */
  readonly error: string | null;
  /** Whether the page can turn it on: in a browser, not in Workshop's panel (S-3.21, S-20.25). */
  readonly canTurnOn: boolean;
}

/** The allowed websites and the public address. */
export interface Security {
  /** The allowed websites in effect. */
  readonly origins: readonly string[];
  /** The staged list, or `null` when nothing is staged. */
  readonly stagedOrigins: readonly string[] | null;
  readonly publicAddress: PublicAddress;
}

function tunnelState(value: unknown): TunnelState {
  return value === "starting" || value === "running" || value === "failed" ? value : "off";
}

/** The staged edit's `[server]`, or `undefined` when nothing is staged. */
function stagedServer(pending: unknown): Record<string, unknown> | undefined {
  if (at(pending, "pending") !== true) {
    return undefined;
  }
  return objectOf(at(at(pending, "config"), "server")) ?? {};
}

/** The screen's data from `GET /admin/config` and `GET /admin/config-pending`, opened in `mode`. */
export function readSecurity(config: unknown, pending: unknown, mode: Mode): Security {
  const entries = at(config, "settings");
  const origins = at(entries, ORIGINS);
  const tunnel = at(entries, TUNNEL);
  const server = stagedServer(pending);
  const state = tunnelState(at(tunnel, "state"));
  return {
    origins: texts(at(origins, "value")),
    stagedOrigins: server === undefined ? null : texts(server["cors_origins"]),
    publicAddress: {
      on: at(tunnel, "value") === true,
      staged: server === undefined ? null : server["public_tunnel"] === true,
      state,
      address: state === "running" ? filled(at(tunnel, "address")) : null,
      error: state === "running" ? null : text(at(tunnel, "error"), null),
      canTurnOn: mode === "browser",
    },
  };
}

// ---- Named keys ----

/** A named key's scope (E-1.17). */
export type Scope = "read" | "stage" | "admin";

/** One named key as listed: never the key (S-3.16). */
export interface NamedKeyRow {
  readonly id: string;
  readonly name: string;
  readonly hint: string;
  /** Anything else reads `admin`, as the Gateway reads keys made before scopes. */
  readonly scope: Scope;
  readonly createdAt: string;
  readonly expiresAt: string | null;
  readonly expired: boolean;
  readonly lastUsedAt: string | null;
}

function scope(value: unknown): Scope {
  return value === "read" || value === "stage" ? value : "admin";
}

/** One row (of the list or the create answer), or `undefined` without an id. */
function keyRow(value: unknown): NamedKeyRow | undefined {
  const id = filled(at(value, "id"));
  if (id === null) {
    return undefined;
  }
  return {
    id,
    name: text(at(value, "name"), ""),
    hint: text(at(value, "hint"), ""),
    scope: scope(at(value, "scope")),
    createdAt: text(at(value, "created_at"), ""),
    expiresAt: filled(at(value, "expires_at")),
    expired: at(value, "expired") === true,
    lastUsedAt: filled(at(value, "last_used_at")),
  };
}

/** A `GET /admin/api-keys` answer, or `undefined` without a `keys` list. */
export function readNamedKeys(value: unknown): NamedKeyRow[] | undefined {
  const keys = at(value, "keys");
  return Array.isArray(keys) ? keys.map(keyRow).filter((row) => row !== undefined) : undefined;
}

/** A new key's name, scope and expiry (an RFC 3339 time, or `null` for never). */
export interface NewKey {
  readonly name: string;
  readonly scope: Scope;
  readonly expiresAt: string | null;
}

/** What making a key gave: the key, handed over this once, and its row. */
export type CreateOutcome =
  | { readonly kind: "created"; readonly key: string; readonly row: NamedKeyRow }
  | { readonly kind: "refused"; readonly refusal: Refusal }
  | { readonly kind: "failed" };

/** What revoking a key gave. */
export type RevokeOutcome = { readonly kind: "revoked" } | { readonly kind: "refused"; readonly refusal: Refusal } | { readonly kind: "failed" };

/** What adding a website gave: a staging's outcome, or the Gateway's problem for it (nothing sent). */
export type OriginOutcome = SettingsOutcome | { readonly kind: "invalid"; readonly message: string };

/** S-20.25's words in Workshop's panel, where the public address is never turned on (S-3.21). */
export const TURN_ON_IN_BROWSER = "Turn this on from Settings opened from the tray.";

/**
 * Whether the public address is locked (decision 621, milestone 18.8): the
 * Gateway refuses to turn it on until the wrong-key slow-down (19.1) is
 * built, and the page refuses first, sending nothing. Lifting the lock in
 * 19.1 is setting this to `false`.
 */
export const PUBLIC_ADDRESS_LOCKED = true;

/** The Gateway's reason while it is locked, word for word (milestone 18.8). */
export const LOCKED_REASON = "The public address is not available yet: it waits for the wrong-key slow-down.";

/** What turning the public address on or off gave: a staging's outcome, or `locked` or `panel` (nothing sent). */
export type TunnelOutcome = SettingsOutcome | { readonly kind: "locked" | "panel"; readonly message: string };

// ---- The calls ----

/** What the service needs: the page's own, or a test's. */
export interface SecurityDeps {
  /** `GET path` (`fresh`: not an answer kept for identical asks), read as S-20.6 says. */
  ask(path: SecurityRoute, fresh: boolean): Promise<unknown>;
  send<M extends "POST" | "DELETE">(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner, S-20.3). */
  report(answer: Answer | undefined): unknown;
  /** Stages one value of the settings through `PUT /admin/config` (S-2.7). */
  stageSetting(path: KeyPath, change: Change): Promise<SettingsOutcome>;
  /** How the page was opened. */
  mode(): Mode;
  /** Whether the public address is locked (decision 621). */
  locked(): boolean;
}

/** The Security screen's calls. */
export interface SecurityService {
  /** Reads the allowed websites and the public address. */
  load(): Promise<Security>;
  /** Stages adding website `origin` (surrounding spaces removed); checked first as the Gateway checks it. */
  addOrigin(origin: string): Promise<OriginOutcome>;
  /** Stages removing website `origin`. */
  removeOrigin(origin: string): Promise<SettingsOutcome>;
  /** Stages turning the public address on or off. */
  setPublicAddress(on: boolean): Promise<TunnelOutcome>;
  /** The named keys, or `undefined` (the reason is shown). */
  listKeys(): Promise<NamedKeyRow[] | undefined>;
  /** Makes a named key; its key is in the outcome only. */
  createKey(key: NewKey): Promise<CreateOutcome>;
  /** Revokes named key `id`. */
  revokeKey(id: string): Promise<RevokeOutcome>;
}

/** A Security service on `deps`. */
export function securityService(deps: SecurityDeps): SecurityService {
  /** A refusal of `answer`, or `failed` with its reason shown as S-20.6 says. */
  function refused(answer: Answer | undefined): { readonly kind: "refused"; readonly refusal: Refusal } | { readonly kind: "failed" } {
    const refusal = readRefusal(answer);
    if (refusal === undefined) {
      deps.report(answer);
      return { kind: "failed" };
    }
    return { kind: "refused", refusal };
  }

  return {
    async load() {
      const [config, pending] = await Promise.all([deps.ask(CONFIG, false), deps.ask(PENDING, false)]);
      return readSecurity(config, pending, deps.mode());
    },
    addOrigin(typed) {
      const origin = typed.trim();
      const problem = originProblem(origin);
      if (problem !== null) {
        return Promise.resolve({ kind: "invalid", message: problem });
      }
      return deps.stageSetting(ORIGINS_PATH, (current) => {
        const now = texts(current);
        return now.some((one) => one.toLowerCase() === origin.toLowerCase()) ? undefined : [...now, origin];
      });
    },
    removeOrigin(origin) {
      return deps.stageSetting(ORIGINS_PATH, (current) => {
        const now = texts(current);
        return now.includes(origin) ? now.filter((one) => one !== origin) : undefined;
      });
    },
    setPublicAddress(on) {
      // In Workshop's panel it is never turned on: refused here, nothing
      // sent (the Gateway's 403 `sign_in_required` stays a second guard).
      if (on && deps.locked()) {
        return Promise.resolve({ kind: "locked", message: LOCKED_REASON });
      }
      if (on && deps.mode() !== "browser") {
        return Promise.resolve({ kind: "panel", message: TURN_ON_IN_BROWSER });
      }
      return deps.stageSetting(TUNNEL_PATH, (current) => ((current === true) === on ? undefined : on));
    },
    async listKeys() {
      // Always afresh: a key just made or revoked shows at once.
      const value = await deps.ask(API_KEYS, true);
      return value === undefined ? undefined : readNamedKeys(value);
    },
    async createKey(key) {
      const body = JSON.stringify({ name: key.name, scope: key.scope, expires_at: key.expiresAt });
      const answer = await deps.send("POST", API_KEYS, body);
      if (answer === undefined || answer.status < 200 || answer.status >= 300) {
        return refused(answer);
      }
      const made = jsonBody(answer);
      const row = keyRow(made);
      const secret = filled(at(made, "key"));
      if (row === undefined || secret === null) {
        // The answer is never shown: it may hold the key.
        deps.report({ status: answer.status, body: "", contentType: null });
        return { kind: "failed" };
      }
      return { kind: "created", key: secret, row };
    },
    async revokeKey(id) {
      const answer = await deps.send("DELETE", `${API_KEYS}/${encodeURIComponent(id)}`, null);
      return answer !== undefined && answer.status === 200 ? { kind: "revoked" } : refused(answer);
    },
  };
}

/** The page's Security service. */
export const security: SecurityService = securityService({
  ask(path, fresh) {
    if (fresh) {
      forget(path);
    }
    return get(path);
  },
  send,
  report,
  stageSetting: (path, change) => settings.stage(path, change),
  mode: pageMode,
  locked: () => PUBLIC_ADDRESS_LOCKED,
});
