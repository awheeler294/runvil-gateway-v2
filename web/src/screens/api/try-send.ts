// Try it's one request on its way (E-2.4; decisions 551, 558 and 564; the
// owner's decision 537, rules 5 and 6), split from try-controller.ts for the
// 500-line limit: what Send would send now (the address, the body read, a
// dry run), the line in place of sending it (a key typed in the body, or a
// body asking for a stream: chats are sent whole), and the request itself,
// through the browser-only sender, until its answer, its time limit or its
// stop. The time limit is 30 s (decision 558), and 300 s for a chat sent
// whole, whose reply comes in one piece at its end (a slow local model;
// S-8.5 lets its first word take 1200 s). A change that went through (not a
// dry run, not on `/docs`) asks the changes bar at once (decision 564); a POST
// that changes no settings never does, and its answer is shown as a plain
// one.

import type { TryAnswer } from "../../core/api.ts";
import type { RouteRow } from "../../services/api-docs.ts";
import { isDryRun } from "../../services/try-it.ts";
import { BODY_ID, SENT_WHOLE, type ShownAnswer, buildBody, buildRequest, notSentKey, shownAnswer } from "../../services/try-request.ts";

/** What sending uses: the page's own sender and the changes bar, or a test's. */
export interface Sender {
  /**
   * Sends `method address` with `body`, checked for keys with the fields
   * marked `writeOnly` (core/api.ts `tryRoute`); `undefined`
   * when nothing was sent or it was stopped.
   */
  send(
    method: string,
    address: string,
    headers: Readonly<Record<string, string>>,
    signal: AbortSignal,
    body?: string | null,
    writeOnly?: readonly string[],
  ): Promise<TryAnswer | undefined>;
  /** Asks the changes bar at once, after a change went through. */
  changed(): void;
}

/** How long Try it waits for an answer before it stops the request. */
export const TIME_LIMIT_MS = 30_000;

/** How long Try it waits for a chat's whole reply (within S-8.5's 1200 s). */
export const CHAT_LIMIT_MS = 300_000;

/** The line when the sender sent nothing: the page is not signed in. */
export const NOT_SENT = "Not sent: this page isn't signed in to the Gateway. Open Settings again from the tray, then try again.";

/** The line when no answer came within the time limit, `limit` ms. */
export function timedOut(limit = TIME_LIMIT_MS): string {
  return `No answer within ${limit / 1_000} s: Try it stopped waiting.`;
}

/** A request ready to send. */
export interface Prepared {
  readonly built: ReturnType<typeof buildRequest>;
  readonly body: ReturnType<typeof buildBody> | null;
  readonly dry: boolean;
  readonly ready: boolean;
}

/** What Send would send now for `route` with the `values` typed: the request, the body read and whether it is a dry run. */
export function prepared(route: RouteRow, values: Readonly<Record<string, string>>): Prepared {
  const built = buildRequest(route.path, route.boxes, values);
  const body = route.body === null ? null : buildBody(values[BODY_ID] ?? "", route.body.writeOnly, route.body.whole);
  const dry = route.boxes.some((box) => isDryRun(box) && (values[box.id] ?? "").trim() !== "");
  return { built, body, dry, ready: built.ready && (body === null || body.text !== null) };
}

/** The line in place of sending `now`: a key typed in its body, or its body asking for a stream; else `null`. */
export function notSentLine(now: Prepared): string | null {
  const keyAt = now.body?.keyAt ?? null;
  if (keyAt !== null) {
    return notSentKey(keyAt);
  }
  return now.body?.streamed === true ? SENT_WHOLE : null;
}

/** How long Try it waits for `route`'s answer. */
export function limitOf(route: RouteRow): number {
  return route.body?.whole === true ? CHAT_LIMIT_MS : TIME_LIMIT_MS;
}

/** How a request ended: its answer as shown, or a plain line. */
export interface Outcome {
  readonly answer: ShownAnswer | null;
  readonly line: string | null;
}

/**
 * Sends `now` to `route` from `place`; `settle` is told once how it ended,
 * unless it is stopped first with the function given back (Close, or
 * leaving the route or the screen), which stops the request.
 */
export function sendOne(deps: Sender, route: RouteRow, now: Prepared, place: "screen" | "docs", settle: (outcome: Outcome) => void): () => void {
  const own = new AbortController();
  const limit = limitOf(route);
  const kind = route.tryIt.offered ? route.tryIt.kind : "reading";
  const staged = route.marks.some((mark) => mark.kind === "staged");
  const change = kind === "reading" || kind === "light" ? undefined : { staged, dry: now.dry, onDocs: place === "docs" };
  let open = true;
  let timer: ReturnType<typeof setTimeout> | undefined;
  const finish = (outcome: Outcome): void => {
    if (open) {
      open = false;
      clearTimeout(timer);
      settle(outcome);
    }
  };
  timer = setTimeout(() => {
    own.abort();
    finish({ answer: null, line: timedOut(limit) });
  }, limit);
  void deps.send(route.method, now.built.address, now.built.headers, own.signal, now.body?.text ?? null, route.body?.writeOnly ?? []).then((raw) => {
    if (!open) {
      return;
    }
    if (raw !== undefined && change !== undefined && !change.dry && raw.status >= 200 && raw.status < 300 && place === "screen") {
      deps.changed();
    }
    finish(raw === undefined ? { answer: null, line: NOT_SENT } : { answer: shownAnswer(raw, change), line: null });
  });
  return () => {
    open = false;
    clearTimeout(timer);
    own.abort();
  };
}
