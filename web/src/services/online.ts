// The online models in effect, for the Remote page (S-20.14): the
// `[[model]]` entries of `GET /admin/config`'s `config` (S-2.6, S-16.2),
// each with its connection's key `status` and `hint` from `GET
// /admin/endpoints` (S-16.26), read field by field. One store, asked every
// 5 seconds while a screen watches and the page is showing, and again
// after an Apply or a Revert (decision 454).

import { forget, get, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import { readEndpoints } from "./endpoints.ts";
import type { ConfigAnswer } from "../types/api.ts";
import { at, filled, list, loose, objectOf, positive, text } from "./fields.ts";

/** The routes (S-2.6, S-16.26). */
export const CONFIG = "/admin/config";
const ENDPOINTS = "/admin/endpoints";

/** How often the list is asked while showing (decision 454). */
export const LIST_EVERY_MS = 5_000;

/** One online model, as the config gives it. */
export interface OnlineModel {
  readonly name: string;
  /** `chat`, `embedding`, `classifier` or `speech` (S-16.2); `chat` when not given. */
  readonly kind: string;
  /** `context`, or `null`. */
  readonly context: number | null;
  /** `images`: "Vision". */
  readonly images: boolean;
  /** The provider's name for it. */
  readonly upstream: string;
  /** Its first connection's id, or `null`. */
  readonly endpoint: string | null;
  /** Every connection it comes through, in order (the Remote page lists it under each). */
  readonly endpoints: readonly string[];
}

/** A key's status, as `GET /admin/endpoints` gives it. */
export type KeyStatus = "set" | "missing" | "reenter";

/** One row of the Remote page. */
export interface OnlineRow extends OnlineModel {
  /** Its connection's key status, or `null` when that connection is not in effect. */
  readonly keyStatus: KeyStatus | null;
  readonly hint: string | null;
}

/** One model, or `undefined` without a name. */
function readModel(value: unknown): OnlineModel | undefined {
  const name = filled(at(value, "name"));
  if (name === null) {
    return undefined;
  }
  const endpoints = list(at(value, "endpoints")).filter((id): id is string => typeof id === "string" && id !== "");
  return {
    name,
    kind: filled(at(value, "kind")) ?? "chat",
    context: positive(at(value, "context")),
    images: at(value, "images") === true,
    upstream: text(at(value, "upstream"), ""),
    endpoint: endpoints[0] ?? null,
    endpoints: [...new Set(endpoints)],
  };
}

/** The online models of a `GET /admin/config` answer, in its order; `undefined` without a `config` object. */
export function readOnlineModels(value: unknown): OnlineModel[] | undefined {
  const config = objectOf(loose<ConfigAnswer>(value).config);
  if (config === undefined) {
    return undefined;
  }
  return list(config["model"])
    .map(readModel)
    .filter((model) => model !== undefined);
}

/** A connection's key, as these rows need it. */
export interface ConnectionKey {
  readonly id: string;
  readonly status: KeyStatus;
  readonly hint: string | null;
}

/** `models` with their connection's key status and hint. */
export function withKeys(models: readonly OnlineModel[], connections: readonly ConnectionKey[]): OnlineRow[] {
  return models.map((model) => {
    const connection = connections.find((one) => one.id === model.endpoint);
    return { ...model, keyStatus: connection?.status ?? null, hint: connection?.hint ?? null };
  });
}

/** A row's connection: "<endpoint id> · key set" when its key is set, else its id (S-20.14). */
export function endpointLabel(row: OnlineRow): string {
  if (row.endpoint === null) {
    return "";
  }
  return row.keyStatus === "set" ? `${row.endpoint} · key set` : row.endpoint;
}

/** Whether the row's connection needs a key; "＋ Add API key" (S-20.14, with Secrets, feature 35) will use it. */
export function needsKey(row: OnlineRow): boolean {
  return row.keyStatus === "missing" || row.keyStatus === "reenter";
}

/** The list: `known` once a first answer was read. */
export interface Online {
  readonly known: boolean;
  readonly rows: readonly OnlineRow[];
}

/** What the store needs: the page's own, or a test's. */
export interface OnlineDeps {
  /** `GET /admin/config`, read as S-20.6 says. */
  askConfig(fresh: boolean): Promise<unknown>;
  /** `GET /admin/endpoints`, read as S-20.6 says. */
  askEndpoints(fresh: boolean): Promise<unknown>;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /** Shows S-20.6's notice for an answer that is not the one expected. */
  unreadable(): void;
}

/** The online models' store. */
export interface OnlineStore extends Watchable<Online> {
  /** Asks afresh now, and waits for the answer. */
  refresh(): Promise<void>;
}

/** An online models store on `deps`. */
export function onlineStore(deps: OnlineDeps): OnlineStore {
  let asked = 0;
  let used = 0;
  let keys: ConnectionKey[] = [];
  let models: OnlineModel[] = [];
  const made = makeStore<Online>({ known: false, rows: [] }, () => deps.every(LIST_EVERY_MS, () => ask(false)));

  async function ask(fresh: boolean): Promise<void> {
    asked += 1;
    const mine = asked;
    const [config, connections] = await Promise.all([deps.askConfig(fresh), deps.askEndpoints(fresh)]);
    if (mine < used) {
      return;
    }
    used = mine;
    const read = readEndpoints(connections);
    if (read !== undefined) {
      keys = read.rows.map((row) => ({ id: row.id, status: row.status, hint: row.hint }));
    }
    if (config !== undefined) {
      const found = readOnlineModels(config);
      if (found === undefined) {
        deps.unreadable();
        return;
      }
      models = found;
      made.set({ known: true, rows: withKeys(models, keys) });
    } else if (made.store.now().known) {
      made.set({ known: true, rows: withKeys(models, keys) });
    }
  }

  return { ...made.store, refresh: () => ask(true) };
}

/** The page's online models. */
export const online: OnlineStore = onlineStore({
  askConfig(fresh) {
    if (fresh) {
      forget(CONFIG);
    }
    return get(CONFIG);
  },
  askEndpoints(fresh) {
    if (fresh) {
      forget(ENDPOINTS);
    }
    return get(ENDPOINTS);
  },
  every: (intervalMs, task) => every(intervalMs, task, CONFIG),
  unreadable: () => notify("error", unreadable(200)),
});
