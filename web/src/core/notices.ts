// What the page tells the owner about its calls (S-20.3, S-20.4, S-20.6):
// red and green notices, the "can't reach the Gateway" banner, the one
// "not signed in" alert, the note shown while waiting for Workshop and the
// restart notice (S-20.21). The core keeps them here; a part of the frame
// draws them.

import type { Stop } from "./store.ts";

/** A link at a notice's end (decision 538: "Open its log"). */
export interface NoticeLink {
  readonly label: string;
  readonly open: () => void;
}

/** What a notice may carry besides its words. */
export interface NoticeExtra {
  /** A link at its end. */
  readonly link?: NoticeLink;
  /** Words in the link's place (inside Workshop's panel), shown dim. */
  readonly aside?: string;
  /** The model whose failed load this notice reports (the owner's decision, 2026-12-04). */
  readonly model?: string;
}

/** A red (error) or green (success) notice. */
export interface Notice extends NoticeExtra {
  readonly kind: "error" | "success";
  /** Its words, always shown as text. */
  readonly text: string;
}

/** Everything there is to show. */
export interface Shown {
  /** The notices, oldest first. */
  readonly notices: readonly Notice[];
  /** Whether the last call found no Gateway (S-20.6). */
  readonly unreachable: boolean;
  /** The "not signed in" message, once a call was refused (S-20.3). */
  readonly alert: string | null;
  /** The note shown in Workshop's panel without a good bridge (S-20.4). */
  readonly waiting: string | null;
  /** The restart notice (S-20.21): it stays, with no close, until the page is reopened. */
  readonly restart: string | null;
}

/** S-20.6's banner while no answer arrives. */
export const UNREACHABLE = "Can't reach the Gateway. Is it running?";

let shown: Shown = { notices: [], unreachable: false, alert: null, waiting: null, restart: null };
const watchers = new Set<(now: Shown) => void>();

function change(next: Shown): void {
  shown = next;
  for (const watcher of watchers) {
    watcher(shown);
  }
}

/** Adds a notice, with its link or aside, unless one with the same words is already shown. */
export function notify(kind: Notice["kind"], text: string, extra: NoticeExtra = {}): void {
  if (shown.notices.some((notice) => notice.kind === kind && notice.text === text)) {
    return;
  }
  change({ ...shown, notices: [...shown.notices, { kind, text, ...extra }] });
}

/** Removes every red and green notice (not the banner, the alert or the restart notice). */
export function clearNotices(): void {
  if (shown.notices.length > 0) {
    change({ ...shown, notices: [] });
  }
}

/** Removes the failed-load notices of `model` only, after it loaded; other notices stay. */
export function clearLoadFailures(model: string): void {
  const kept = shown.notices.filter((notice) => notice.model !== model);
  if (kept.length !== shown.notices.length) {
    change({ ...shown, notices: kept });
  }
}

/** Removes a notice the owner closed. */
export function dismiss(notice: Notice): void {
  change({ ...shown, notices: shown.notices.filter((known) => known !== notice) });
}

/** Shows or hides the "can't reach" banner. */
export function setUnreachable(unreachable: boolean): void {
  if (shown.unreachable !== unreachable) {
    change({ ...shown, unreachable });
  }
}

/** Whether the banner is shown. */
export function isUnreachable(): boolean {
  return shown.unreachable;
}

/** Shows the one "not signed in" message; the banner goes. */
export function setAlert(text: string): void {
  change({ ...shown, alert: text, unreachable: false });
}

/** Shows the note for a page waiting for Workshop. */
export function setWaiting(text: string): void {
  change({ ...shown, waiting: text });
}

/** Shows the restart notice (S-20.21) until the page is reopened. */
export function setRestart(text: string): void {
  if (shown.restart !== text) {
    change({ ...shown, restart: text });
  }
}

/**
 * Takes the restart notice away: after a profile switch back to the
 * running profile, which needs no restart (S-20.22, PLAN-PROFILES.md
 * decision 4).
 */
export function clearRestart(): void {
  if (shown.restart !== null) {
    change({ ...shown, restart: null });
  }
}

/** Calls `watcher` now and at every change, until the stop it gives. */
export function watch(watcher: (now: Shown) => void): Stop {
  const own = (now: Shown): void => watcher(now);
  watchers.add(own);
  own(shown);
  return () => {
    watchers.delete(own);
  };
}
