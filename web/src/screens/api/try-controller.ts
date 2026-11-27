// Try it under the opened route of the API screen (E-2.4; the owner's
// decision 537, decisions 540 and 551), apart from drawing it: opened with
// the route's boxes filled from its examples and the sign-in pill; typing
// changes the values without drawing the screen again (the box keeps its
// focus; the view keeps the address up to date itself); Send sends one
// request at a time, through the browser-only sender, and shows its answer;
// Copy copies the body shown, then says "Copied" for a moment. Close, or
// leaving the route or the screen, stops a request on its way and drops its
// late answer. A request with no answer within the time limit (30 s; the
// page's other calls have none of their own) is stopped too, and a plain
// line says so; so does one the sender would not send (the page is not
// signed in). The controller (controller.ts) never opens it inside
// Workshop's panel.
//
// Reading routes (GET, HEAD) and, since 17.2, changing routes that ask
// first ("ask" and "red") are opened; "light" routes wait for 17.3. On a
// changing route: the body box starts from the example (keys as "***"), the
// revision box is filled from the page's own read when Try it opens and on
// "Read again" (decision 547; a value typed meanwhile is kept); Send… asks
// "Are you sure?" (try-words.ts), Cancel sends nothing and Yes sends exactly
// the request it showed, kept when it opened (typing, "Read again" and a late
// revision read change nothing while it is open); a dry run is sent at once; a key typed in the body is
// never sent (decision 548), and a body that is not JSON yet is not either.
// A change that went through (not a dry run) asks the changes bar at once,
// on the API screen only: `/docs` has none (decision 549).

import type { TryAnswer } from "../../core/api.ts";
import type { RouteRow } from "../../services/api-docs.ts";
import { type TryBox, type TryKind, isDryRun } from "../../services/try-it.ts";
import { BODY_ID, type ShownAnswer, buildBody, buildRequest, notSentKey, shownAnswer } from "../../services/try-request.ts";
import { type Sure, sureOf } from "../../services/try-words.ts";

/** What Try it uses: the page's own sender, the clipboard and the sign-in, or a test's. */
export interface TryDeps {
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
  /** Copies `text`. */
  copy(text: string): void;
  /** Whether the page is signed in now. */
  signedIn(): boolean;
  /** The settings' revision, read afresh (`GET /admin/config-dirty`); `undefined` when it could not be read. */
  revision(): Promise<string | undefined>;
  /** Asks the changes bar at once, after a change went through. */
  changed(): void;
}

/** The sign-in pill: sent with the page's sign-in, no sign-in needed, or not signed in. */
export type Pill = "signed-in" | "open" | "signed-out";

/** Try it as shown. */
export interface TryView {
  /** The route's key. */
  readonly key: string;
  /** How the route is sent: reading, or a change asked first. */
  readonly kind: TryKind;
  readonly pill: Pill;
  readonly boxes: readonly TryBox[];
  /** The values typed, by box id; the body under `BODY_ID` when the route takes one. */
  readonly values: Readonly<Record<string, string>>;
  /** The address Send sends. */
  readonly address: string;
  /** Whether Send can send it: every address box filled, the body JSON. */
  readonly ready: boolean;
  /** "This is not valid JSON yet: …", or `null`. */
  readonly bodyError: string | null;
  /** Whether "Change nothing (dry run)" is ticked. */
  readonly dry: boolean;
  /** Whether a request is on its way ("Sending…"; Send rests). */
  readonly sending: boolean;
  readonly answer: ShownAnswer | null;
  /** A plain line in place of an answer: not sent, or no answer in time; else `null`. */
  readonly line: string | null;
  /** Whether Copy says "Copied". */
  readonly copied: boolean;
  /** "Are you sure?" while it is open, else `null`. */
  readonly confirm: Sure | null;
}

/** Try it, for the screen's controller. */
export interface TrySession {
  /** What is shown, or `null` when closed. */
  view(): TryView | null;
  /** Opens Try it on `route`, when it is a reading route or a change asked first. */
  open(route: RouteRow): void;
  /** Closes it, stopping a request on its way. */
  close(): void;
  /** Keeps `value` for the box `id`; draws nothing. */
  type(id: string, value: string): void;
  /** Sends a reading request or a dry run, or asks "Are you sure?" first. */
  send(): void;
  /** "Yes": sends what "Are you sure?" showed. */
  yes(): void;
  /** "Cancel": closes "Are you sure?", sending nothing. */
  cancel(): void;
  /** "Read again" or "Fill it in": the revision read afresh into its box. */
  reread(): void;
  /** "Back to the example": the body box as it started. */
  resetBody(): void;
  /** Copies the answer's body. */
  copy(): void;
}

/** How long Copy says "Copied". */
const COPIED_MS = 1_200;

/** How long Try it waits for an answer before it stops the request. */
export const TIME_LIMIT_MS = 30_000;

/** The line when the sender sent nothing: the page is not signed in. */
export const NOT_SENT = "Not sent: this page isn't signed in to the Gateway. Open Settings again from the tray, then try again.";

/** The line when no answer came within the time limit. */
export function timedOut(): string {
  return `No answer within ${TIME_LIMIT_MS / 1_000} s: Try it stopped waiting.`;
}

/** A request ready to send. */
interface Prepared {
  readonly built: ReturnType<typeof buildRequest>;
  readonly body: ReturnType<typeof buildBody> | null;
  readonly dry: boolean;
  readonly ready: boolean;
}

/** The revision box's id. */
const REVISION_ID = "query:revision";

/** What Send would send now: the request, the body read and whether it is a dry run. */
function prepared(route: RouteRow, values: Readonly<Record<string, string>>): Prepared {
  const built = buildRequest(route.path, route.boxes, values);
  const body = route.body === null ? null : buildBody(values[BODY_ID] ?? "", route.body.writeOnly);
  const dry = route.boxes.some((box) => isDryRun(box) && (values[box.id] ?? "").trim() !== "");
  return { built, body, dry, ready: built.ready && (body === null || body.text !== null) };
}

/** Try it at `place`, drawing again through `redraw` when something shown changes. */
export function trySession(deps: TryDeps, redraw: () => void, place: "screen" | "docs" = "screen"): TrySession {
  let route: RouteRow | null = null;
  let values: Record<string, string> = {};
  let request: AbortController | null = null;
  let answer: ShownAnswer | null = null;
  let line: string | null = null;
  let copied = false;
  let confirm: Sure | null = null;
  /** The request "Are you sure?" shows, sent as it is on Yes. */
  let asked: Prepared | null = null;
  /** Each opening's own mark, so a late revision read for an earlier one is dropped. */
  let opening = 0;
  let copyTimer: ReturnType<typeof setTimeout> | undefined;
  let limitTimer: ReturnType<typeof setTimeout> | undefined;

  const unCopy = (): void => {
    clearTimeout(copyTimer);
    copied = false;
  };

  const close = (): void => {
    clearTimeout(limitTimer);
    request?.abort();
    request = null;
    route = null;
    values = {};
    answer = null;
    line = null;
    confirm = null;
    asked = null;
    opening += 1;
    unCopy();
  };

  /** Reads the revision into its box; `always`: over a value typed meanwhile too. */
  const readRevision = (always: boolean): void => {
    if (route === null || !(REVISION_ID in values)) {
      return;
    }
    const mine = opening;
    const before = values[REVISION_ID];
    void deps.revision().then((revision) => {
      const stale = opening !== mine || route === null || confirm !== null;
      if (stale || revision === undefined || (!always && values[REVISION_ID] !== before)) {
        return;
      }
      values[REVISION_ID] = revision;
      redraw();
    });
  };

  /** Sends `now`, with no question asked. */
  const sendNow = (now: Prepared): void => {
    if (route === null || request !== null) {
      return;
    }
    if (!now.ready || (now.body?.keyAt ?? null) !== null) {
      return;
    }
    const kind = route.tryIt.offered ? route.tryIt.kind : "reading";
    const change = kind === "reading" ? undefined : { staged: route.marks.some((mark) => mark.kind === "staged"), dry: now.dry, onDocs: place === "docs" };
    const own = new AbortController();
    request = own;
    answer = null;
    line = null;
    unCopy();
    limitTimer = setTimeout(() => {
      if (request === own) {
        own.abort();
        request = null;
        line = timedOut();
        redraw();
      }
    }, TIME_LIMIT_MS);
    redraw();
    void deps.send(route.method, now.built.address, now.built.headers, own.signal, now.body?.text ?? null, route.body?.writeOnly ?? []).then((raw) => {
      if (request !== own) {
        return;
      }
      clearTimeout(limitTimer);
      request = null;
      answer = raw === undefined ? null : shownAnswer(raw, change);
      line = raw === undefined ? NOT_SENT : null;
      if (raw !== undefined && change !== undefined && !change.dry && raw.status >= 200 && raw.status < 300 && place === "screen") {
        deps.changed();
      }
      redraw();
    });
  };

  return {
    view() {
      if (route === null) {
        return null;
      }
      const now = prepared(route, values);
      let pill: Pill = "signed-out";
      if (route.signIn === "open") {
        pill = "open";
      } else if (deps.signedIn()) {
        pill = "signed-in";
      }
      return {
        key: route.key,
        kind: route.tryIt.offered ? route.tryIt.kind : "reading",
        pill,
        boxes: route.boxes,
        values: { ...values },
        address: now.built.address,
        ready: now.ready,
        bodyError: now.body?.error ?? null,
        dry: now.dry,
        sending: request !== null,
        answer,
        line,
        copied,
        confirm,
      };
    },
    open(row) {
      close();
      if (!row.tryIt.offered || row.tryIt.kind === "light") {
        return;
      }
      route = row;
      values = Object.fromEntries(row.boxes.filter((box) => !box.secret).map((box) => [box.id, box.value]));
      if (row.body !== null) {
        values[BODY_ID] = row.body.example;
      }
      readRevision(false);
    },
    close,
    type(id, value) {
      if (route !== null && confirm === null && id in values) {
        values[id] = value;
      }
    },
    send() {
      if (route === null || request !== null || confirm !== null) {
        return;
      }
      const now = prepared(route, values);
      if (!now.ready) {
        return;
      }
      const keyAt = now.body?.keyAt ?? null;
      if (keyAt !== null) {
        answer = null;
        line = notSentKey(keyAt);
        redraw();
        return;
      }
      if (!route.tryIt.offered || route.tryIt.kind === "reading" || now.dry) {
        sendNow(now);
        return;
      }
      line = null;
      asked = now;
      confirm = sureOf(route, { address: now.built.address, headers: now.built.headers, body: now.body?.text ?? null }, values, place === "docs");
      redraw();
    },
    yes() {
      const now = asked;
      if (confirm === null || now === null) {
        return;
      }
      confirm = null;
      asked = null;
      sendNow(now);
    },
    cancel() {
      if (confirm !== null) {
        confirm = null;
        asked = null;
        redraw();
      }
    },
    reread() {
      if (route === null || confirm !== null) {
        return;
      }
      answer = null;
      redraw();
      readRevision(true);
    },
    resetBody() {
      if (route === null || route.body === null || confirm !== null) {
        return;
      }
      values[BODY_ID] = route.body.example;
      line = null;
      redraw();
    },
    copy() {
      if (answer === null || answer.body === null) {
        return;
      }
      deps.copy(answer.body);
      unCopy();
      copied = true;
      redraw();
      copyTimer = setTimeout(() => {
        copied = false;
        redraw();
      }, COPIED_MS);
    },
  };
}
