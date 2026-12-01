// The changes waiting to be applied (S-20.21, S-2.8 to S-2.10), for the
// changes bar on every screen: `GET /admin/config-dirty` asked every 5
// seconds while the bar watches and the page is showing, and afresh after
// each staging; the review (`GET /admin/config-pending`), kept while
// something is staged and read again when it was staged again; Apply and Revert
// with the revision of the latest review (decision 453, E-1.2), one at a
// time. A 412 reads the review again and gives it back (E-3.4); every other
// refusal (S-20.21's 422, 500 and 503, E-1.3's 409) is given back for the
// review to show, the edit still staged. A done Apply or Revert is told to
// Workshop's panel (S-20.4), gets its green notice (S-20.6), and the
// screens are read again. After an apply needing a restart, `restart`
// stays true until the page is reopened.

import type { Answer } from "../core/bridge.ts";
import type { PathOf } from "../core/api.ts";
import { announce, forget, get, report, send, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { askAgain, every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import type { ApplyAnswer, ConfigDirty, RevertAnswer } from "../types/api.ts";
import { filled, loose } from "./fields.ts";
import { stagedEndpointIds } from "./providers.ts";
import { type Refusal, jsonBody, readRefusal } from "./refusals.ts";
import { type Review, readReview } from "./review.ts";

/** The routes (S-2.8 to S-2.10). */
export const DIRTY = "/admin/config-dirty";
export const PENDING = "/admin/config-pending";
export const APPLY = "/admin/config-apply";
export const REVERT = "/admin/config-revert";

/** The routes the screens read, asked again after an Apply or a Revert (decision 454). */
const READ_AGAIN = ["/admin/config", "/admin/endpoints", "/admin/library", "/admin/profiles"] as const;

/** How often the dirty check is asked while showing (S-20.21). */
export const DIRTY_EVERY_MS = 5_000;

/** S-20.21's green notice after an apply. */
export const APPLIED = "Settings applied";

/** The green notice after a revert (the approved bar sketch). */
export const REVERTED = "Changes reverted.";

/** The changes bar's state. */
export interface Changes {
  /** A first dirty check was read. */
  readonly known: boolean;
  /** Something is staged: the bar shows. */
  readonly dirty: boolean;
  /** An Apply ("Applying…") or a Revert is waiting for its answer. */
  readonly busy: "apply" | "revert" | null;
  /** An apply needed a restart: the restart notice stays until the page is reopened. */
  readonly restart: boolean;
  /** The latest review read, or `null`. */
  readonly review: Review | null;
}

/** What an Apply gave. */
export type ApplyOutcome =
  | { readonly kind: "applied"; readonly restartRequired: boolean }
  /** Nothing was staged (`applied` false). */
  | { readonly kind: "nothing" }
  /** 412: the review read again, to show instead (E-3.4). */
  | { readonly kind: "stale"; readonly review: Review | undefined }
  /** Refused: shown in the review; the edit stays staged. */
  | { readonly kind: "refused"; readonly refusal: Refusal }
  /** No answer to use; its reason is already shown (S-20.6), or nothing was sent. */
  | { readonly kind: "failed" }
  /** Another Apply or Revert is waiting. */
  | { readonly kind: "busy" };

/** What a Revert gave. */
export type RevertOutcome = Exclude<ApplyOutcome, { readonly kind: "applied" } | { readonly kind: "nothing" }> | { readonly kind: "reverted" };

/** A dirty check: whether something is staged, and its revision. */
export function readDirty(value: unknown): { dirty: boolean; revision: string | null } | undefined {
  const read = loose<ConfigDirty>(value);
  if (read.dirty === undefined) {
    return undefined;
  }
  return { dirty: read.dirty === true, revision: filled(read.revision) };
}

/** What the store needs: the page's own, or a test's. */
export interface ChangesDeps {
  /** `GET /admin/config-dirty` (`fresh`: not an answer kept for identical asks), read as S-20.6 says. */
  ask(fresh: boolean): Promise<unknown>;
  send<M extends "GET" | "POST">(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner, S-20.3); its JSON, or `undefined`. */
  report(answer: Answer | undefined): unknown;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  notify(kind: "success" | "error", text: string): void;
  /** Tells Workshop's panel an action (S-20.4); nothing in a browser. */
  announce(action: string): void;
  /** After an Apply or a Revert: the screens' lists are read again. */
  settled(): void;
  /** Shows S-20.6's notice for an answer that is not the one expected. */
  unreadable(): void;
}

/** The changes' store. */
export interface ChangesStore extends Watchable<Changes> {
  /** Asks the dirty check afresh now (after a staging), and waits for it. */
  refresh(): Promise<void>;
  /** Reads the review; `undefined` when there is none to use (the reason is shown). */
  review(): Promise<Review | undefined>;
  apply(): Promise<ApplyOutcome>;
  revert(): Promise<RevertOutcome>;
}

/** A changes store on `deps`. */
export function changesStore(deps: ChangesDeps): ChangesStore {
  let asked = 0;
  let used = 0;
  /** The revision Apply and Revert carry: the latest review's, or the last write's answer. */
  let revision: string | null = null;
  /**
   * The dirty check's revision whose review could not be read: not asked
   * again until staged again, so a closed red notice stays closed (S-20.6).
   */
  let failed: string | null = null;
  const made = makeStore<Changes>({ known: false, dirty: false, busy: null, restart: false, review: null }, () =>
    deps.every(DIRTY_EVERY_MS, () => ask(false)),
  );
  const change = (next: Partial<Changes>): void => made.set({ ...made.store.now(), ...next });

  async function ask(fresh: boolean): Promise<void> {
    asked += 1;
    const mine = asked;
    const value = await deps.ask(fresh);
    if (value === undefined || mine < used) {
      return;
    }
    const read = readDirty(value);
    if (read === undefined) {
      deps.unreadable();
      return;
    }
    used = mine;
    change({ known: true, dirty: read.dirty });
    // While something is staged the review is kept, so the bar can count
    // the changes; staged again since it was read (by the page, Workshop
    // or a program), it is read again, so it shows the current changes
    // and Apply and Revert carry their revision (E-1.2).
    const now = made.store.now();
    if (now.busy !== null) {
      return;
    }
    const newer = read.revision !== null && read.revision !== revision;
    if (read.dirty && (now.review === null || newer)) {
      if (read.revision !== null && read.revision === failed) {
        return;
      }
      failed = (await review()) === undefined ? read.revision : null;
    } else if (!read.dirty && now.review !== null) {
      change({ review: null });
    }
  }

  async function review(): Promise<Review | undefined> {
    const value = deps.report(await deps.send("GET", PENDING, null));
    if (value === undefined) {
      return undefined;
    }
    const read = readReview(value);
    if (read === undefined) {
      deps.unreadable();
      return undefined;
    }
    revision = read.revision;
    change({ review: read });
    return read;
  }

  /** Sends Apply or Revert with the revision; the answer, or what it came to. */
  async function write(path: typeof APPLY | typeof REVERT): Promise<Answer | Exclude<ApplyOutcome, { kind: "applied" | "nothing" }>> {
    if (revision === null && (await review()) === undefined) {
      return { kind: "failed" };
    }
    if (revision === null) {
      return { kind: "failed" };
    }
    const answer = await deps.send("POST", `${path}?revision=${encodeURIComponent(revision)}`, null);
    if (answer !== undefined && answer.status === 200) {
      return answer;
    }
    const refusal = readRefusal(answer);
    if (refusal === undefined) {
      deps.report(answer);
      return { kind: "failed" };
    }
    if (refusal.status === 412) {
      return { kind: "stale", review: await review() };
    }
    return { kind: "refused", refusal };
  }

  /** After a done Apply or Revert: tells Workshop, shows the notice, reads again. */
  async function done(action: "apply" | "revert", answer: Answer, words: string): Promise<void> {
    revision = filled(loose<ApplyAnswer | RevertAnswer>(jsonBody(answer)).revision) ?? revision;
    change({ review: null });
    deps.announce(action);
    deps.notify("success", words);
    deps.settled();
    await ask(true);
  }

  /** Runs `run` as the one Apply or Revert, `busy` meanwhile. */
  async function alone<T>(which: "apply" | "revert", run: () => Promise<T>): Promise<T | { kind: "busy" }> {
    if (made.store.now().busy !== null) {
      return { kind: "busy" };
    }
    change({ busy: which });
    try {
      return await run();
    } finally {
      change({ busy: null });
    }
  }

  return {
    ...made.store,
    refresh: () => ask(true),
    review,
    apply: () =>
      alone("apply", async (): Promise<ApplyOutcome> => {
        const answer = await write(APPLY);
        if (!("status" in answer)) {
          return answer;
        }
        const body = loose<ApplyAnswer>(jsonBody(answer));
        const applied = body.applied;
        if (typeof applied !== "boolean") {
          deps.unreadable();
          return { kind: "failed" };
        }
        if (!applied) {
          revision = filled(body.revision) ?? revision;
          await ask(true);
          return { kind: "nothing" };
        }
        const restartRequired = body.restart_required === true;
        if (restartRequired) {
          change({ restart: true });
        }
        await done("apply", answer, APPLIED);
        return { kind: "applied", restartRequired };
      }),
    revert: () =>
      alone("revert", async (): Promise<RevertOutcome> => {
        const answer = await write(REVERT);
        if (!("status" in answer)) {
          return answer;
        }
        await done("revert", answer, REVERTED);
        return { kind: "reverted" };
      }),
  };
}

/** The page's changes. */
export const changes: ChangesStore = changesStore({
  ask(fresh) {
    if (fresh) {
      forget(DIRTY);
    }
    return get(DIRTY);
  },
  send,
  report,
  every: (intervalMs, task) => every(intervalMs, task, DIRTY),
  notify,
  announce,
  settled() {
    for (const route of READ_AGAIN) {
      askAgain(route);
    }
  },
  unreadable: () => notify("error", unreadable(200)),
});

/**
 * The staged edit's connections (decision 452), as the screens use them:
 * `null` when nothing is staged, `undefined` when that is not known yet
 * (no dirty check read, or the review of a staged edit not read).
 */
export function stagedOf(now: Changes): readonly string[] | null | undefined {
  if (!now.known) {
    return undefined;
  }
  if (!now.dirty) {
    return null;
  }
  return now.review === null ? undefined : (stagedEndpointIds(now.review.config) ?? []);
}

/** The page's staged connections, watched through the changes. */
export const stagedConnections: Watchable<readonly string[] | null | undefined> = {
  now: () => stagedOf(changes.now()),
  watch: (watcher) => changes.watch((now) => watcher(stagedOf(now))),
};

/** Reads the review now and gives the staged edit's connections (`null`: none, or no review to use). */
export async function readStagedConnections(): Promise<readonly string[] | null> {
  const review = await changes.review();
  return review === undefined || !review.pending ? null : (stagedEndpointIds(review.config) ?? []);
}
