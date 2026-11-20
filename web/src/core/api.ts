// The page's calls to the Gateway (S-20.2 to S-20.6): in a browser, requests
// to the page's own address carrying the sign-in cookie (never a key); in
// Workshop's panel, messages through the bridge. Every answer is read as
// S-20.6 says, and after a 401 the page asks for nothing more (S-20.3).

import type { Answer } from "./bridge.ts";
import { notify, setAlert, setUnreachable } from "./notices.ts";
import type { Mode } from "./registry.ts";

/** How a call is made. */
type Transport = (method: string, path: string, body: string | null) => Promise<Answer>;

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

/** How long a `GET`'s answer is shared with identical ones. */
const SHARED_MS = 1_000;

/** Each path's last `GET`: when it was asked, and its answer. */
const asked = new Map<string, { at: number; answer: Promise<unknown> }>();

/** A call from a browser: the page's own address, with its cookie. */
async function fetched(method: string, path: string, body: string | null): Promise<Answer> {
  const init: RequestInit = { method, credentials: "same-origin", cache: "no-store" };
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

/** Makes calls in `opened` mode: through `bridge` in Workshop's panel. */
export function connect(opened: Mode, bridge?: Transport): void {
  mode = opened;
  transport = bridge ?? fetched;
  state = "live";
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
function parsed(text: string): unknown {
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return undefined;
  }
}

/** The error envelope's message (C-11.1), if `value` is one. */
function envelopeMessage(value: unknown): string | undefined {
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

/** Reads `answer` as S-20.6 says; the JSON it holds, or `undefined`. */
function read(answer: Answer): unknown {
  if (answer.status === 0) {
    setUnreachable(true);
    return undefined;
  }
  setUnreachable(false);
  if (answer.status === 401) {
    state = "signed-out";
    setAlert(mode === "panel" ? KEY_REFUSED : NOT_SIGNED_IN);
    return undefined;
  }
  const value = isJson(answer.contentType) ? parsed(answer.body) : undefined;
  if (answer.status >= 200 && answer.status < 300 && value !== undefined) {
    return value;
  }
  const message = envelopeMessage(value);
  if (message !== undefined && answer.status >= 400) {
    notify("error", message);
  } else if (answer.status === 403) {
    notify("error", THIS_COMPUTER_ONLY);
  } else {
    notify("error", unreadable(answer.status));
  }
  return undefined;
}

/**
 * Calls `method path` (always under `/admin/`, S-20.5) and reads the answer;
 * its JSON, or `undefined` when there is none to use (the reason is shown).
 * Calls the page may not make give `undefined` and are not sent.
 */
export async function call(method: string, path: string, body: string | null = null): Promise<unknown> {
  return report(await send(method, path, body));
}

/**
 * Sends `method path` (always under `/admin/`) and gives the answer as it
 * came, showing nothing: for a caller that decides whether to [`report`]
 * it. `undefined` when the page may not call; such a call is not sent.
 */
export async function send(method: string, path: string, body: string | null): Promise<Answer | undefined> {
  if (!path.startsWith("/admin/")) {
    throw new Error(`the page calls only /admin/ routes, not ${path}`);
  }
  if (state !== "live") {
    return undefined;
  }
  const answer = await transport(method, path, body);
  return state === "live" ? answer : undefined;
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
export function get(path: string): Promise<unknown> {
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
