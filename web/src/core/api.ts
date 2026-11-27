// The page's calls to the Gateway (S-20.2 to S-20.6): in a browser, requests
// to the page's own address carrying the sign-in cookie (never a key); in
// Workshop's panel, messages through the bridge. Every answer is read as
// S-20.6 says, and after a 401 the page asks for nothing more (S-20.3).

import type { Answer } from "./bridge.ts";
import { UNREACHABLE, notify, setAlert, setUnreachable } from "./notices.ts";
import type { Mode } from "./registry.ts";
import type { Method, Routes } from "../types/routes.ts";

/**
 * A path the Gateway documents for `M` (`web/src/types/routes.ts`, made from
 * `docs/openapi.json`), with or without a query: the page calls only
 * documented routes (E-2.5, S-20.5), which `tsc` checks.
 */
export type PathOf<M extends Method> = Routes[M] | `${Routes[M]}?${string}`;

/** How a call is made; `signal` may stop it (a browser's request is cancelled). */
type Transport = (method: string, path: string, body: string | null, signal?: AbortSignal) => Promise<Answer>;

/** Whether the page may call: `live`, or never (`inert`, `signed-out`). */
type State = "live" | "inert" | "signed-out";

/** S-20.3's message in a browser. */
export const NOT_SIGNED_IN =
  "This page isn't signed in to the Gateway. Open Settings from the Gateway's tray icon. " +
  "(After the Gateway restarts, open it again from there.)";

/** S-20.3's message in Workshop's panel. */
export const KEY_REFUSED = "Workshop's key for the Gateway was refused.";

/** S-20.6's notice for a bare 403. */
export const THIS_COMPUTER_ONLY = "The Settings page works only on the computer the Gateway runs on.";

let state: State = "inert";
let mode: Mode = "browser";
let transport: Transport = () => Promise.resolve({ status: 0, body: "", contentType: null });
let announcer: (action: string) => void = () => undefined;

/** How long a `GET`'s answer is shared with identical ones. */
const SHARED_MS = 1_000;

/** Each path's last `GET`: when it was asked, and its answer. */
const asked = new Map<string, { at: number; answer: Promise<unknown> }>();

/** A call from a browser: the page's own address, with its cookie. */
async function fetched(method: string, path: string, body: string | null, signal?: AbortSignal): Promise<Answer> {
  const init: RequestInit = { method, credentials: "same-origin", cache: "no-store" };
  if (signal !== undefined) {
    init.signal = signal;
  }
  if (body !== null) {
    init.body = body;
    init.headers = { "content-type": "application/json" };
  }
  try {
    const response = await fetch(path, init);
    return {
      status: response.status,
      body: await response.text(),
      contentType: response.headers.get("content-type"),
    };
  } catch {
    return { status: 0, body: "", contentType: null };
  }
}

/** S-20.6's notice for an answer that is not the JSON expected. */
export function unreadable(status: number): string {
  return `The Gateway sent an answer this page can't read (${status}).`;
}

/**
 * Makes calls in `opened` mode: through `bridge` in Workshop's panel, where
 * `tell` posts the actions of S-20.4 to Workshop.
 */
export function connect(opened: Mode, bridge?: Transport, tell?: (action: string) => void): void {
  mode = opened;
  transport = bridge ?? fetched;
  announcer = tell ?? (() => undefined);
  state = "live";
}

/** Tells Workshop's panel `action` (S-20.4: `download-started`, …); nothing in a browser. */
export function announce(action: string): void {
  if (state === "live" && mode === "panel") {
    announcer(action);
  }
}

/** Whether calls may be made now. */
export function live(): boolean {
  return state === "live";
}

/** Whether `text` is a JSON media type. */
function isJson(contentType: string | null): boolean {
  const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
  return type === "application/json" || type.endsWith("+json");
}

/** `text` as JSON, or `undefined`. */
export function parsed(text: string): unknown {
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

/** The error envelope's message (C-11.1), if `value` is one. */
export function envelopeMessage(value: unknown): string | undefined {
  if (value === null || typeof value !== "object") {
    return undefined;
  }
  const error = (value as Record<string, unknown>)["error"];
  if (error === null || typeof error !== "object") {
    return undefined;
  }
  const message = (error as Record<string, unknown>)["message"];
  return typeof message === "string" ? message : undefined;
}

/** An answer read: its JSON, or S-20.6's words for it (`notice`: shown as a red notice). */
type Read = { readonly json: unknown } | { readonly words: string; readonly notice: boolean };

/**
 * Reads `answer` as S-20.6 says, apart from the red notice: no answer
 * shows the banner (an answer hides it), a 401 S-20.3's alert and the page
 * asks for nothing more.
 */
function readAnswer(answer: Answer): Read {
  if (answer.status === 0) {
    setUnreachable(true);
    return { words: UNREACHABLE, notice: false };
  }
  setUnreachable(false);
  if (answer.status === 401) {
    state = "signed-out";
    const words = mode === "panel" ? KEY_REFUSED : NOT_SIGNED_IN;
    setAlert(words);
    return { words, notice: false };
  }
  const value = isJson(answer.contentType) ? parsed(answer.body) : undefined;
  if (answer.status >= 200 && answer.status < 300 && value !== undefined) {
    return { json: value };
  }
  const message = envelopeMessage(value);
  if (message !== undefined && answer.status >= 400) {
    return { words: message, notice: true };
  }
  return { words: answer.status === 403 ? THIS_COMPUTER_ONLY : unreadable(answer.status), notice: true };
}

/** Reads `answer` as S-20.6 says; the JSON it holds, or `undefined`. */
function read(answer: Answer): unknown {
  const done = readAnswer(answer);
  if ("json" in done) {
    return done.json;
  }
  if (done.notice) {
    notify("error", done.words);
  }
  return undefined;
}

/**
 * Reads `answer` as S-20.6 says, but gives a failure's words instead of a
 * red notice, for a part that shows them itself (the folder window, which
 * would hide a notice behind it): the error envelope's message, S-20.6's
 * words for a bare 403, an unreadable answer or no answer, S-20.3's for a
 * 401. The banner and S-20.3's alert still show, and after a 401 the page
 * asks for nothing more.
 */
export function readHere(answer: Answer): { readonly json: unknown } | { readonly words: string } {
  const done = readAnswer(answer);
  return "json" in done ? { json: done.json } : { words: done.words };
}

/**
 * Calls `method path` (always under `/admin/`, S-20.5) and reads the answer;
 * its JSON, or `undefined` when there is none to use (the reason is shown).
 * Calls the page may not make give `undefined` and are not sent.
 */
export async function call<M extends Method>(method: M, path: PathOf<M>, body: string | null = null): Promise<unknown> {
  return report(await send(method, path, body));
}

/**
 * Sends `method path` (always under `/admin/`) and gives the answer as it
 * came, showing nothing: for a caller that decides whether to [`report`]
 * it. `undefined` when the page may not call, or `signal` stopped the call
 * (in a browser the request is cancelled; through Workshop, which has no
 * way to cancel, its answer is dropped); such a call is never shown.
 */
export async function send<M extends Method>(
  method: M,
  path: PathOf<M>,
  body: string | null,
  signal?: AbortSignal,
): Promise<Answer | undefined> {
  if (!path.startsWith("/admin/")) {
    throw new Error(`the page calls only /admin/ routes, not ${path}`);
  }
  // Asked afresh each time: the signal may stop the call while it runs.
  const usable = (): boolean => state === "live" && signal?.aborted !== true;
  if (!usable()) {
    return undefined;
  }
  const answer = await transport(method, path, body, signal);
  return usable() ? answer : undefined;
}

/**
 * The documented routes outside `/admin/` the page reads, in a browser only:
 * the API description (E-2.1), for the API screen, which stands in for
 * `/docs` (decision 512). Workshop's proxy forwards only `/admin/` routes
 * (C-8.4), so inside its panel these are never asked for.
 */
export type BrowserOnlyPath = Extract<Routes["GET"], "/openapi.json">;

/**
 * `GET path` in a browser, read as S-20.6 says (a 401 shows S-20.3's
 * message); its JSON, or `undefined`. In Workshop's panel, or when the page
 * may not call, nothing is sent and it gives `undefined`.
 */
export async function inBrowserOnly(path: BrowserOnlyPath): Promise<unknown> {
  if (state !== "live" || mode !== "browser") {
    return undefined;
  }
  const answer = await transport("GET", path, null);
  return state === "live" ? read(answer) : undefined;
}

/** Reads `answer` as S-20.6 says (notices, banner, S-20.3); its JSON, or `undefined`. */
export function report(answer: Answer | undefined): unknown {
  return answer === undefined ? undefined : read(answer);
}

/** The JSON of a successful (2xx) JSON answer, else `undefined`; shows nothing. */
export function jsonOf(answer: Answer | undefined): unknown {
  if (answer === undefined || answer.status < 200 || answer.status >= 300 || !isJson(answer.contentType)) {
    return undefined;
  }
  return parsed(answer.body);
}

/**
 * `GET path`, shared with an identical `GET` asked less than a second ago,
 * so parts that ask together make one call. A call whose answer never
 * comes is not shared after that, so the next ask is a call of its own.
 */
export function get(path: PathOf<"GET">): Promise<unknown> {
  const last = asked.get(path);
  if (last !== undefined && Date.now() - last.at < SHARED_MS) {
    return last.answer;
  }
  const entry = { at: Date.now(), answer: call("GET", path) };
  asked.set(path, entry);
  return entry.answer;
}

/** Drops the answer kept for `GET path`, so the next ask is a fresh call. */
export function forget(path: string): void {
  asked.delete(path);
}
