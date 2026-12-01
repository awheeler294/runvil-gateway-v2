// The Secrets screen's parts behind the scenes (S-20.23; the screen waits
// for the owner's OK on the sketch): its rows, read field by field
// (decision 456) from the connections (`GET /admin/endpoints`, S-16.26),
// the Hugging Face token (`GET /admin/hf/token`, S-17.8), the web search
// key (its `status` and `hint` in `GET /admin/config`'s `settings`, S-2.12;
// a row only when `[tools.web_search]` is set up) and the variables of the
// `.env` file (`GET /admin/env`, S-2.3); a `${NAME}` written in
// `gateway.toml` for a key is read from `GET /admin/config`'s `config`.
//
// Saving stages the key by the route S-20.23 names: a connection's through
// `POST /admin/endpoints/{id}` with only `api_key` (S-16.27), the Hugging
// Face token through `PUT /admin/hf/token` (and "Remove" through
// `DELETE`), the web search key through `PUT /admin/config` (S-2.7, the
// settings stager). Each carries a revision (S-20.21): a connection's is
// read afresh just before, so a staging made since the screen's read never
// makes it stale; a blank key or `***` is never sent. A typed key goes only
// into that call's body (S-20.29): this file keeps nothing, so the key
// lives only as long as the caller's own variable.

import type { Answer } from "../core/bridge.ts";
import type { PathOf } from "../core/api.ts";
import { forget, get, report, send } from "../core/api.ts";
import { askAgain } from "../core/poll.ts";
import { changes } from "./changes.ts";
import { type StageOutcome, endpoints } from "./endpoints.ts";
import type { ConfigAnswer, Endpoint, EndpointList, EnvAnswer, HfToken, Variable } from "../types/api.ts";
import { at, filled, list, loose, objectOf, text } from "./fields.ts";
import { STALE, readRefusal } from "./refusals.ts";
import { type Change, type KeyPath, type SettingsOutcome, settings } from "./stage-settings.ts";

export type { Answer, StageOutcome };

/** The routes (S-16.26, S-17.8, S-2.6, S-2.3). */
export const ENDPOINTS = "/admin/endpoints";
export const HF_TOKEN = "/admin/hf/token";
export const CONFIG = "/admin/config";
export const ENV = "/admin/env";

/** The routes the rows are read from. */
export type SecretsRoute = typeof ENDPOINTS | typeof HF_TOKEN | typeof CONFIG | typeof ENV;

/** The web search key's setting (S-2.12) and its place in the settings document. */
export const SEARCH_KEY = "tools.web_search.api_key";
const SEARCH_KEY_PATH: KeyPath = ["tools", "web_search", "api_key"];

/** A key's state (S-2.12): anything else reads `missing`. */
export type KeyStatus = "set" | "missing" | "reenter";

/** Which key a row holds. */
export type SecretKind = "connection" | "hf" | "web_search";

/** One row of S-20.23. */
export interface SecretRow {
  readonly kind: SecretKind;
  /** The connection's id; `hf` and `web_search` for the other two. */
  readonly id: string;
  readonly status: KeyStatus;
  readonly hint: string | null;
  /** The models a connection serves (shown when there is no hint). */
  readonly models: readonly string[];
  /** `NAME` when `gateway.toml` gives the key as `${NAME}`: "From the environment variable <NAME>". */
  readonly variable: string | null;
  /** The Hugging Face token comes from `HF_TOKEN` (`source: "environment"`). */
  readonly byEnvironment: boolean;
  /** `HF_TOKEN` decides and a token saved from the page is kept too (its own `stored` status). */
  readonly savedKept: boolean;
  /** "＋ Add key" or "Replace"; none while `HF_TOKEN` decides. */
  readonly offer: "add" | "replace" | null;
}

/** One variable of the `.env` file or named by a `${NAME}` (S-2.3), read only. */
export interface EnvRow {
  readonly name: string;
  readonly set: boolean;
  readonly hint: string | null;
  readonly usedBy: readonly string[];
}

/** What the screen shows. */
export interface Secrets {
  readonly rows: readonly SecretRow[];
  readonly variables: readonly EnvRow[];
  /** The Hugging Face token's revision as read, sent with its staging (S-20.21). */
  readonly hfRevision: string | null;
}

/** The answers the rows are read from; any may be missing. */
export interface SecretsAnswers {
  readonly endpoints?: unknown;
  readonly hfToken?: unknown;
  readonly config?: unknown;
  readonly env?: unknown;
}

function status(value: unknown): KeyStatus {
  return value === "set" || value === "reenter" ? value : "missing";
}

/** `NAME` when `value` is one `${NAME}` reference and nothing else (as the Gateway shows it, S-2.6). */
function reference(value: unknown): string | null {
  const name = typeof value === "string" ? /^\$\{([^{}$]+)\}$/.exec(value)?.[1] : undefined;
  return name ?? null;
}

function secretRow(kind: SecretKind, id: string, value: unknown, more: Partial<SecretRow> = {}): SecretRow {
  const fields = loose<Pick<HfToken, "status" | "hint">>(value);
  const read = status(fields.status);
  return {
    kind,
    id,
    status: read,
    hint: text(fields.hint, null),
    models: [],
    variable: null,
    byEnvironment: false,
    savedKept: false,
    offer: read === "missing" ? "add" : "replace",
    ...more,
  };
}

/** The connections' rows, each with the `${NAME}` its `[[endpoint]]` entry gives. */
function connectionRows(answer: unknown, config: unknown): SecretRow[] {
  const written = new Map<string, string | null>();
  for (const entry of list(at(config, "endpoint"))) {
    const id = filled(at(entry, "id"));
    if (id !== null) {
      written.set(id, reference(at(entry, "api_key")));
    }
  }
  return list(loose<EndpointList>(answer).endpoints).flatMap((endpoint) => {
    const id = filled(loose<Endpoint>(endpoint).id);
    if (id === null) {
      return [];
    }
    const models = list(loose<Endpoint>(endpoint).models).flatMap((model) => {
      const name = filled(at(model, "name"));
      return name === null ? [] : [name];
    });
    return [secretRow("connection", id, endpoint, { models, variable: written.get(id) ?? null })];
  });
}

/** The Hugging Face token's row, or none without an answer. */
function hfRow(answer: unknown, config: unknown): SecretRow[] {
  const token = loose<HfToken>(answer);
  if (objectOf(answer) === undefined || token.status === undefined) {
    return [];
  }
  const byEnvironment = token.source === "environment";
  const more: Partial<SecretRow> = {
    variable: reference(at(at(config, "hf"), "token")),
    byEnvironment,
    savedKept: byEnvironment && status(token.stored) !== "missing",
  };
  return [secretRow("hf", "hf", answer, byEnvironment ? { ...more, offer: null } : more)];
}

/** The web search key's row, only when `[tools.web_search]` is set up. */
function searchRow(answer: unknown): SecretRow[] {
  const reply = loose<ConfigAnswer>(answer);
  const config = reply.config;
  const section = objectOf(at(at(config, "tools"), "web_search"));
  if (section === undefined) {
    return [];
  }
  const entry = at(reply.settings, SEARCH_KEY);
  return [secretRow("web_search", "web_search", entry, { variable: reference(section["api_key"]) })];
}

/** The `.env` list (S-2.3). */
function envRows(answer: unknown): EnvRow[] {
  return list(loose<EnvAnswer>(answer).variables).flatMap((raw) => {
    const variable = loose<Variable>(raw);
    const name = filled(variable.name);
    if (name === null) {
      return [];
    }
    return [
      {
        name,
        set: variable.set === true,
        hint: text(variable.hint, null),
        usedBy: list(variable.used_by).filter((one) => typeof one === "string"),
      },
    ];
  });
}

/** S-20.23's rows and the `.env` list from `answers`; a missing or bad answer gives none of its rows. */
export function readSecrets(answers: SecretsAnswers): Secrets {
  const config = loose<ConfigAnswer>(answers.config).config;
  return {
    rows: [...connectionRows(answers.endpoints, config), ...hfRow(answers.hfToken, config), ...searchRow(answers.config)],
    variables: envRows(answers.env),
    hfRevision: filled(loose<HfToken>(answers.hfToken).revision),
  };
}

/** The rows "＋ Add a key" offers: those without a key that can take one. */
export function withoutKey(rows: readonly SecretRow[]): SecretRow[] {
  return rows.filter((row) => row.status === "missing" && row.offer !== null);
}

/**
 * What a save gave: a staging's outcome, or `empty`: nothing sent for a
 * blank key, or for `***`, which the Gateway reads as "keep the saved key"
 * (and would save as a real Hugging Face token).
 */
export type SaveOutcome = SettingsOutcome | { readonly kind: "empty" };

/** What the service needs: the page's own, or a test's. */
export interface SecretsDeps {
  /** `GET path` (`fresh`: not an answer kept for identical asks), read as S-20.6 says. */
  ask(path: SecretsRoute, fresh: boolean): Promise<unknown>;
  send<M extends "POST" | "PUT" | "DELETE">(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner, S-20.3). */
  report(answer: Answer | undefined): unknown;
  /** Stages one value of the settings through `PUT /admin/config` (S-2.7). */
  stageSetting(path: KeyPath, change: Change): Promise<SettingsOutcome>;
  /** After a staging: the changes bar and the settings are asked again (S-20.21). */
  staged(): void | Promise<void>;
  /** After a 412: the staged edit and the settings are read again (S-20.21). */
  stale(): void;
}

/** The Secrets screen's calls. */
export interface SecretsService {
  /** Asks the four routes and reads the rows. */
  load(): Promise<Secrets>;
  /** Stages `key` for the row (the Hugging Face token with `hfRevision`, read afresh when `null`). */
  saveKey(row: Pick<SecretRow, "kind" | "id">, key: string, hfRevision: string | null): Promise<SaveOutcome>;
  /** Stages removing the saved Hugging Face token (S-17.8). */
  removeHfToken(hfRevision: string | null): Promise<StageOutcome>;
}

/** A Secrets service on `deps`. */
export function secretsService(deps: SecretsDeps): SecretsService {
  /**
   * Stages `body` by `method` at `target` (under `route`) with the revision
   * `known`, or, when `null`, the one `route` gives when read afresh just
   * before, so a staging made since an earlier read never makes it stale.
   */
  async function stage(
    route: typeof ENDPOINTS | typeof HF_TOKEN,
    target: string,
    method: "POST" | "PUT" | "DELETE",
    body: string | null,
    known: string | null,
  ): Promise<StageOutcome> {
    const revision = known ?? filled(loose<HfToken | EndpointList>(await deps.ask(route, true)).revision);
    if (revision === null) {
      return { kind: "failed" };
    }
    const query = `?revision=${encodeURIComponent(revision)}` as const;
    const answer =
      method === "POST"
        ? await deps.send("POST", `${ENDPOINTS}/${encodeURIComponent(target)}${query}`, body)
        : method === "PUT"
          ? await deps.send("PUT", `${HF_TOKEN}${query}`, body)
          : await deps.send("DELETE", `${HF_TOKEN}${query}`, null);
    if (answer !== undefined && answer.status === 200) {
      await deps.staged();
      return { kind: "staged" };
    }
    const refusal = readRefusal(answer);
    if (refusal === undefined) {
      deps.report(answer);
      return { kind: "failed" };
    }
    if (refusal.status === 412) {
      deps.stale();
      return { kind: "stale", message: STALE };
    }
    return { kind: "refused", refusal };
  }

  return {
    async load() {
      const [endpointsAnswer, hfToken, config, env] = await Promise.all([
        deps.ask(ENDPOINTS, false),
        deps.ask(HF_TOKEN, false),
        deps.ask(CONFIG, false),
        deps.ask(ENV, false),
      ]);
      return readSecrets({ endpoints: endpointsAnswer, hfToken, config, env });
    },
    saveKey(row, key, hfRevision) {
      const trimmed = key.trim();
      if (trimmed === "" || trimmed === "***") {
        return Promise.resolve({ kind: "empty" });
      }
      switch (row.kind) {
        case "connection":
          // Only `api_key` (S-16.27), with a revision read just before.
          return stage(ENDPOINTS, row.id, "POST", JSON.stringify({ api_key: key }), null);
        case "hf":
          return stage(HF_TOKEN, "", "PUT", JSON.stringify({ token: key }), hfRevision);
        case "web_search":
          return deps.stageSetting(SEARCH_KEY_PATH, () => key);
      }
    },
    removeHfToken: (hfRevision) => stage(HF_TOKEN, "", "DELETE", null, hfRevision),
  };
}

/** The page's Secrets service. */
export const secrets: SecretsService = secretsService({
  ask(path, fresh) {
    if (fresh) {
      forget(path);
    }
    return get(path);
  },
  send,
  report,
  stageSetting: (path, change) => settings.stage(path, change),
  async staged() {
    forget(HF_TOKEN);
    askAgain(CONFIG);
    await Promise.all([changes.refresh(), endpoints.refresh()]);
  },
  stale() {
    forget(HF_TOKEN);
    void changes.refresh();
    void changes.review();
    askAgain(CONFIG);
  },
});
