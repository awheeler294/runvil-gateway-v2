// The connections in effect (S-20.26, S-20.19, S-20.20), from `GET
// /admin/endpoints` (S-16.26): one store the providers screen, the Remote
// page and Settings > Endpoints share. It asks every 5 seconds while a
// screen watches and the page is showing (decision 454). It stages a
// connect (`POST /admin/endpoints/{id}`, S-16.27) or a removal (`DELETE`,
// S-16.28) with the revision of its latest read (decision 453), the key
// only in the call's body (S-20.29). After a 412 it reads again and says
// the settings changed (S-20.21); a refusal is given back with where it
// points, for the screen to place (decision 455).

import type { Answer } from "../core/bridge.ts";
import type { PathOf } from "../core/api.ts";
import { forget, get, report, send, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { askAgain, every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import type { Endpoint, EndpointList, EndpointModel } from "../types/api.ts";
import { filled, list, loose, objectOf, text } from "./fields.ts";
import { changes } from "./changes.ts";
import { type Refusal, STALE, jsonBody, readRefusal } from "./refusals.ts";

/** The route (S-16.26). */
export const ENDPOINTS = "/admin/endpoints";

/** The settings, read again after a 412 (S-20.21). */
const CONFIG = "/admin/config";

/** How often the list is asked while showing (decision 454). */
export const LIST_EVERY_MS = 5_000;

/** One connection's model (`name` and the provider's `upstream`). */
export interface EndpointModelRow {
  readonly name: string;
  readonly upstream: string;
}

/** One connection in effect, its key only as `status` and `hint` (S-2.12). */
export interface EndpointRow {
  readonly id: string;
  readonly protocol: string;
  readonly baseUrl: string;
  /** `set`, `missing` or `reenter` (anything else reads `missing`). */
  readonly status: "set" | "missing" | "reenter";
  readonly hint: string | null;
  readonly models: readonly EndpointModelRow[];
}

/** The list: `known` once a first answer was read. */
export interface Endpoints {
  readonly known: boolean;
  /** The revision of the latest read or staging (E-1.1), sent with the next staging. */
  readonly revision: string | null;
  /** The built-in providers and their formats (S-16.25). */
  readonly supported: Readonly<Record<string, string>>;
  readonly rows: readonly EndpointRow[];
}

/** One row, or `undefined` without an id. */
function readRow(value: unknown): EndpointRow | undefined {
  const row = loose<Endpoint>(value);
  const id = filled(row.id);
  if (id === null) {
    return undefined;
  }
  const status = row.status;
  return {
    id,
    protocol: text(row.protocol, ""),
    baseUrl: text(row.base_url, ""),
    status: status === "set" || status === "reenter" ? status : "missing",
    hint: text(row.hint, null),
    models: list(row.models).flatMap((raw) => {
      const model = loose<EndpointModel>(raw);
      const name = filled(model.name);
      return name === null ? [] : [{ name, upstream: text(model.upstream, "") }];
    }),
  };
}

/** A `GET /admin/endpoints` answer, or `undefined` without an `endpoints` list. */
export function readEndpoints(value: unknown): Endpoints | undefined {
  const reply = loose<EndpointList>(value);
  const endpoints = reply.endpoints;
  if (!Array.isArray(endpoints)) {
    return undefined;
  }
  const supported: Record<string, string> = {};
  for (const [id, protocol] of Object.entries(objectOf(reply.supported) ?? {})) {
    if (typeof protocol === "string") {
      supported[id] = protocol;
    }
  }
  return {
    known: true,
    revision: filled(reply.revision),
    supported,
    rows: endpoints.map(readRow).filter((row) => row !== undefined),
  };
}

/** What a staging gave. */
export type StageOutcome =
  /** Staged: the changes bar counts it. */
  | { readonly kind: "staged" }
  /** 412: read again; show `message`, keeping what the owner typed. */
  | { readonly kind: "stale"; readonly message: string }
  /** Refused (nothing staged): the screen shows it (decision 455). */
  | { readonly kind: "refused"; readonly refusal: Refusal }
  /** No answer to use; its reason is already shown (S-20.6), or nothing was sent. */
  | { readonly kind: "failed" };

/** What the store needs: the page's own, or a test's. */
export interface EndpointsDeps {
  /** `GET /admin/endpoints` (`fresh`: not an answer kept for identical asks), read as S-20.6 says. */
  ask(fresh: boolean): Promise<unknown>;
  send<M extends "POST" | "DELETE">(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner, S-20.3). */
  report(answer: Answer | undefined): unknown;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /**
   * After a staging: the changes bar asks again (S-20.21); the staging is
   * given back only once it has read the review, so the screens see the
   * staged edit at once (decision 452).
   */
  staged(): void | Promise<void>;
  /** After a 412: the staged edit and the settings are read again (S-20.21). */
  stale(): void;
  /** Shows S-20.6's notice for an answer that is not the list. */
  unreadable(): void;
}

/** The connections' store. */
export interface EndpointsStore extends Watchable<Endpoints> {
  /** Asks afresh now, and waits for the answer. */
  refresh(): Promise<void>;
  /** Stages connecting provider `id`, or adding models to it, with `body` (S-16.27). */
  connect(id: string, body: object): Promise<StageOutcome>;
  /** Stages removing connection `id` (S-16.28). */
  remove(id: string): Promise<StageOutcome>;
}

/** A connections store on `deps`. */
export function endpointsStore(deps: EndpointsDeps): EndpointsStore {
  let asked = 0;
  let used = 0;
  const made = makeStore<Endpoints>({ known: false, revision: null, supported: {}, rows: [] }, () =>
    deps.every(LIST_EVERY_MS, () => ask(false)),
  );

  async function ask(fresh: boolean): Promise<void> {
    asked += 1;
    const mine = asked;
    const value = await deps.ask(fresh);
    if (value === undefined || mine < used) {
      return;
    }
    const read = readEndpoints(value);
    if (read === undefined) {
      deps.unreadable();
      return;
    }
    used = mine;
    made.set(read);
  }

  async function stage(method: "POST" | "DELETE", id: string, body: string | null): Promise<StageOutcome> {
    if (made.store.now().revision === null) {
      await ask(true);
    }
    const revision = made.store.now().revision;
    if (revision === null) {
      return { kind: "failed" };
    }
    const path = `${ENDPOINTS}/${encodeURIComponent(id)}?revision=${encodeURIComponent(revision)}` as const;
    const answer = method === "POST" ? await deps.send("POST", path, body) : await deps.send("DELETE", path, null);
    if (answer !== undefined && answer.status === 200) {
      const next = filled(loose<EndpointList>(jsonBody(answer)).revision);
      if (next !== null) {
        made.set({ ...made.store.now(), revision: next });
      }
      await Promise.all([deps.staged(), ask(true)]);
      return { kind: "staged" };
    }
    const refusal = readRefusal(answer);
    if (refusal === undefined) {
      deps.report(answer);
      return { kind: "failed" };
    }
    if (refusal.status === 412) {
      deps.stale();
      await ask(true);
      return { kind: "stale", message: STALE };
    }
    return { kind: "refused", refusal };
  }

  return {
    ...made.store,
    refresh: () => ask(true),
    connect: (id, body) => stage("POST", id, JSON.stringify(body)),
    remove: (id) => stage("DELETE", id, null),
  };
}

/** The page's connections. */
export const endpoints: EndpointsStore = endpointsStore({
  ask(fresh) {
    if (fresh) {
      forget(ENDPOINTS);
    }
    return get(ENDPOINTS);
  },
  send,
  report,
  every: (intervalMs, task) => every(intervalMs, task, ENDPOINTS),
  staged: () => changes.refresh(),
  stale() {
    void changes.refresh();
    void changes.review();
    askAgain(CONFIG);
  },
  unreadable: () => notify("error", unreadable(200)),
});
