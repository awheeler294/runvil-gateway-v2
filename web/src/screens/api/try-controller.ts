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
// signed in). In this first version only reading routes (GET, HEAD) are
// sent. The controller (controller.ts) never opens it inside Workshop's
// panel.

import type { TryAnswer } from "../../core/api.ts";
import type { RouteRow } from "../../services/api-docs.ts";
import type { TryBox } from "../../services/try-it.ts";
import { type ShownAnswer, buildRequest, shownAnswer } from "../../services/try-request.ts";

/** What Try it uses: the page's own sender, the clipboard and the sign-in, or a test's. */
export interface TryDeps {
  /** Sends `method address` (core/api.ts `tryRoute`); `undefined` when nothing was sent or it was stopped. */
  send(method: string, address: string, headers: Readonly<Record<string, string>>, signal: AbortSignal): Promise<TryAnswer | undefined>;
  /** Copies `text`. */
  copy(text: string): void;
  /** Whether the page is signed in now. */
  signedIn(): boolean;
}

/** The sign-in pill: sent with the page's sign-in, no sign-in needed, or not signed in. */
export type Pill = "signed-in" | "open" | "signed-out";

/** Try it as shown. */
export interface TryView {
  /** The route's key. */
  readonly key: string;
  readonly pill: Pill;
  readonly boxes: readonly TryBox[];
  /** The values typed, by box id. */
  readonly values: Readonly<Record<string, string>>;
  /** The address Send sends. */
  readonly address: string;
  /** Whether Send can send it. */
  readonly ready: boolean;
  /** Whether a request is on its way ("Sending…"; Send rests). */
  readonly sending: boolean;
  readonly answer: ShownAnswer | null;
  /** A plain line in place of an answer: not sent, or no answer in time; else `null`. */
  readonly line: string | null;
  /** Whether Copy says "Copied". */
  readonly copied: boolean;
}

/** Try it, for the screen's controller. */
export interface TrySession {
  /** What is shown, or `null` when closed. */
  view(): TryView | null;
  /** Opens Try it on `route`, when it is a reading route with Try it. */
  open(route: RouteRow): void;
  /** Closes it, stopping a request on its way. */
  close(): void;
  /** Keeps `value` for the box `id`; draws nothing. */
  type(id: string, value: string): void;
  /** Sends the request, unless one is on its way or an address box is empty. */
  send(): void;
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

/** Try it, drawing again through `redraw` when something shown changes. */
export function trySession(deps: TryDeps, redraw: () => void): TrySession {
  let route: RouteRow | null = null;
  let values: Record<string, string> = {};
  let request: AbortController | null = null;
  let answer: ShownAnswer | null = null;
  let line: string | null = null;
  let copied = false;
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
    unCopy();
  };

  return {
    view() {
      if (route === null) {
        return null;
      }
      const built = buildRequest(route.path, route.boxes, values);
      let pill: Pill = "signed-out";
      if (route.signIn === "open") {
        pill = "open";
      } else if (deps.signedIn()) {
        pill = "signed-in";
      }
      return {
        key: route.key,
        pill,
        boxes: route.boxes,
        values: { ...values },
        address: built.address,
        ready: built.ready,
        sending: request !== null,
        answer,
        line,
        copied,
      };
    },
    open(row) {
      close();
      if (!row.tryIt.offered || row.tryIt.kind !== "reading") {
        return;
      }
      route = row;
      values = Object.fromEntries(row.boxes.filter((box) => !box.secret).map((box) => [box.id, box.value]));
    },
    close,
    type(id, value) {
      if (route !== null && id in values) {
        values[id] = value;
      }
    },
    send() {
      if (route === null || request !== null) {
        return;
      }
      const built = buildRequest(route.path, route.boxes, values);
      if (!built.ready) {
        return;
      }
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
      void deps.send(route.method, built.address, built.headers, own.signal).then((raw) => {
        if (request !== own) {
          return;
        }
        clearTimeout(limitTimer);
        request = null;
        answer = raw === undefined ? null : shownAnswer(raw);
        line = raw === undefined ? NOT_SENT : null;
        redraw();
      });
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
