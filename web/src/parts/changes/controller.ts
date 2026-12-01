// The changes bar's controller (S-20.21; S-2.8 to S-2.10, E-1.2, E-1.3), as
// the owner's approved sketch draws it (sketches/changes-not-applied-bar.html),
// apart from drawing it. While the changes store says something is staged
// (by the page, Workshop or a program), the bar shows "Changes not applied
// yet" and the count of its review's rows. Review opens the rows under the
// bar: each setting, its value now and after, when it takes effect (a key
// only as "(new key)", "(removed)" or "(unchanged)"), and the restart line.
// Apply shows "Applying…" until the answer; a refusal (422 with every
// problem, 409 for a hand edit, 500, 503) is shown in the review, the edit
// still staged; a 412 shows the new review instead (E-3.4). Revert asks
// first in the page's own panel (S-20.6); a 412 there shows the new review
// with decision 477's words. An Apply that failed (500) also links to the
// Gateway's log (decision 538). After an apply needing a restart,
// the restart notice is shown until the page is reopened.

import type { ApplyOutcome, Changes, RevertOutcome } from "../../services/changes.ts";
import { RESTART_LINE, RESTART_NOTICE, type Review, type ReviewRow } from "../../services/review.ts";
import { makeCleanup } from "../../core/cleanup.ts";
import type { Stop } from "../../core/store.ts";
import { applyTarget } from "../../services/log-links.ts";

export type { ApplyOutcome, Changes, RevertOutcome, Review, ReviewRow };
export { RESTART_LINE, RESTART_NOTICE };

/** The words for a 412 on Revert (decision 477): the review is read again, to look over. */
export const STALE_REVERT = "The settings changed since you opened this. Look over the changes and choose Revert again.";

/** The bar's words (S-20.21). */
export const BAR_TITLE = "Changes not applied yet";

/** Shown while an Apply waits for its answer (S-20.21). */
export const APPLYING = "Applying…";

/** The Review button, closed and open (the approved sketch). */
export const REVIEW = "Review";
export const HIDE_REVIEW = "Hide review";

/** E-1.3's words, shown in the review while gateway.toml was changed by hand since staging. */
export const HAND_EDIT = "gateway.toml was changed by hand after these changes were staged: stage them again or revert them.";

/** The count beside the bar's words. */
export function countText(count: number): string {
  return `· ${count} change${count === 1 ? "" : "s"}`;
}

/** Revert's question (the approved sketch); `null` when the count is not known. */
export function revertQuestion(count: number | null): string {
  const stay = "and the settings in use stay as they are.";
  if (count === 1) {
    return `Revert this change? It is thrown away, ${stay}`;
  }
  if (count === null || count === 0) {
    return `Revert the changes? They are thrown away, ${stay}`;
  }
  return `Revert all ${count} changes? They are thrown away, ${stay}`;
}

/** The changes store, as the bar uses it (services/changes.ts). */
export interface BarStore {
  now(): Changes;
  watch(watcher: (now: Changes) => void): Stop;
  review(): Promise<Review | undefined>;
  apply(): Promise<ApplyOutcome>;
  revert(): Promise<RevertOutcome>;
}

/** What the bar needs: the store, and where the restart notice goes. */
export interface BarDeps {
  readonly store: BarStore;
  /** Shows the restart notice until the page is reopened. */
  restart(text: string): void;
  /** Clears the red and green notices, as Apply does in the approved sketch. */
  clearNotices(): void;
}

/** What the owner can press: Review, Apply, Revert, and the question's Revert (`yes`) and Cancel (`no`). */
export interface Press {
  readonly does: "review" | "apply" | "revert" | "yes" | "no";
}

/** The open review. */
export interface ReviewView {
  /** A refusal, or the hand edit, shown at its top; else `null`. */
  readonly problem: string | null;
  /** Whether the problem is an Apply that failed (500), linked to the Gateway's log (decision 538). */
  readonly problemLog: boolean;
  readonly rows: readonly ReviewRow[];
  /** S-20.21's restart line, or `null`. */
  readonly restartLine: string | null;
}

/** Everything the bar shows. */
export interface BarView {
  /** Something is staged: the bar shows. */
  readonly shown: boolean;
  /** "· <n> changes", or `null` before the review is read. */
  readonly count: string | null;
  /** An Apply waits for its answer: "Applying…". */
  readonly applying: boolean;
  /** An Apply or a Revert waits: the buttons wait too. */
  readonly busy: boolean;
  readonly reviewButton: string;
  /** Revert's question, while asked. */
  readonly question: string | null;
  readonly review: ReviewView | null;
}

/** The open bar. */
export interface Bar {
  press(press: Press): Promise<void>;
  /** Closes it: it watches nothing more. */
  stop(): void;
}

/** Opens the bar on `deps`; `show` is told what to show at each change. */
export function openBar(deps: BarDeps, show: (view: BarView) => void): Bar {
  const { store } = deps;
  let open = false;
  let asking = false;
  let problem: string | null = null;
  /** Whether the problem is a failed Apply's. */
  let problemLog = false;
  /** The revision of the review the problem was shown over. */
  let problemAt: string | null = null;
  let closed = false;

  const rows = (now: Changes): number | null => {
    const count = now.review?.rows.length ?? 0;
    return count === 0 ? null : count;
  };

  const view = (now: Changes): BarView => {
    const count = rows(now);
    const fileChanged = now.review?.fileChanged === true;
    return {
      shown: now.dirty,
      count: count === null ? null : countText(count),
      applying: now.busy === "apply",
      busy: now.busy !== null,
      reviewButton: open ? HIDE_REVIEW : REVIEW,
      question: asking ? revertQuestion(count) : null,
      review: open
        ? {
            problem: problem ?? (fileChanged ? HAND_EDIT : null),
            problemLog: problem !== null && problemLog,
            rows: now.review?.rows ?? [],
            restartLine: now.review?.restartRequired === true ? RESTART_LINE : null,
          }
        : null,
    };
  };

  const render = (): void => {
    if (!closed) {
      show(view(store.now()));
    }
  };

  const cleanup = makeCleanup();
  cleanup.watch(store, (now) => {
    if (now.restart) {
      deps.restart(RESTART_NOTICE);
    }
    // Staged again since (the review was read again): an old refusal goes.
    if (problem !== null && (now.review?.revision ?? null) !== problemAt) {
      problem = null;
    }
    // The bar went: what was open with it goes too.
    if (!now.dirty) {
      open = false;
      asking = false;
      problem = null;
    }
    render();
  });

  /** Shows what an Apply or a Revert came to. */
  const outcome = (done: ApplyOutcome | RevertOutcome, staleWords: string | null): void => {
    problemLog = false;
    switch (done.kind) {
      case "refused":
        problem = done.refusal.message;
        // Only Apply's outcome comes without stale words.
        problemLog = staleWords === null && applyTarget(done.refusal.status) !== null;
        open = true;
        break;
      case "stale":
        problem = staleWords;
        open = true;
        break;
      case "applied":
      case "reverted":
        open = false;
        break;
      default:
        break;
    }
    problemAt = store.now().review?.revision ?? null;
  };

  const idle = (): boolean => !closed && store.now().busy === null;

  return {
    async press({ does }) {
      if (closed) {
        return;
      }
      switch (does) {
        case "review":
          open = !open;
          render();
          if (open && store.now().review === null) {
            await store.review();
          }
          break;
        case "apply":
          if (!idle()) {
            return;
          }
          asking = false;
          problem = null;
          deps.clearNotices();
          render();
          // For Apply a 412 shows the new review instead of words (E-3.4).
          outcome(await store.apply(), null);
          break;
        case "revert":
          if (!idle()) {
            return;
          }
          asking = true;
          break;
        case "no":
          asking = false;
          break;
        case "yes":
          if (!idle()) {
            return;
          }
          asking = false;
          problem = null;
          render();
          outcome(await store.revert(), STALE_REVERT);
          break;
      }
      render();
    },
    stop() {
      closed = true;
      cleanup.run();
    },
  };
}
