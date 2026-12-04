// The page's calls to the Gateway (S-20.2 to S-20.6): in a browser, requests
// to the page's own address carrying the sign-in cookie (never a key); in
// Workshop's panel, messages through the bridge. Every answer is read as
// S-20.6 says, and after a 401 the page asks for nothing more (S-20.3).

import type { Answer } from "./bridge.ts";
import { UNREACHABLE, notify, setAlert, setUnreachable } from "./notices.ts";
import type { Mode } from "./registry.ts";
import type { Method, Routes } from "../types/routes.ts";
import { typedKeyAt } from "./typed-keys.ts";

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

/** How the page was opened: in a browser, or in Workshop's panel. */
export function pageMode(): Mode {
  return mode;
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

/**
 * The documented routes that answer a file the page saves, in a browser
 * only: the logs' ZIP (S-21.10), which answers the sign-in cookie only
 * (S-21.2), so never through Workshop's panel.
 */
export type FilePath = Extract<Routes["GET"], "/admin/logs/export">;

/** A file the Gateway gave, with the plain file name it named; or S-20.6's words for why not. */
export type FileAnswer = { readonly file: Blob; readonly name: string | null } | { readonly words: string };

/** A plain file name: letters, digits, `.`, `_` and `-`, not starting with `.`. */
const PLAIN_NAME = /^[A-Za-z0-9_-][A-Za-z0-9._-]*$/;

/** The plain file name of a `Content-Disposition` header, or `null`. */
function fileName(disposition: string | null): string | null {
  const name = /filename="([^"]*)"/.exec(disposition ?? "")?.[1] ?? null;
  return name !== null && PLAIN_NAME.test(name) ? name : null;
}

/**
 * `GET path` in a browser (decision 575): the page's own address with its
 * cookie and no key, never a stored answer; the file, or the words for a
 * failure as [`readHere`] gives them (the banner and S-20.3's alert still
 * show). In Workshop's panel, or when the page may not call, nothing is
 * sent and it gives `undefined`.
 */
export async function fileInBrowser(path: FilePath): Promise<FileAnswer | undefined> {
  if (state !== "live" || mode !== "browser") {
    return undefined;
  }
  let response: Response;
  try {
    response = await fetch(path, { method: "GET", credentials: "same-origin", cache: "no-store" });
  } catch {
    const lost = readHere({ status: 0, body: "", contentType: null });
    return "words" in lost ? { words: lost.words } : undefined;
  }
  if (state !== "live") {
    return undefined;
  }
  if (response.ok) {
    setUnreachable(false);
    return { file: await response.blob(), name: fileName(response.headers.get("content-disposition")) };
  }
  const answer = { status: response.status, body: await response.text(), contentType: response.headers.get("content-type") };
  const read = readHere(answer);
  return "words" in read ? { words: read.words } : { words: unreadable(answer.status) };
}

/**
 * The stop button's one call (S-20.28), in a browser only: exactly `POST
 * /shutdown` with the page's cookie, the answer as it came. It is the only
 * way the page sends that route: [`send`] and Try it never do (decision
 * 537). When the Gateway accepts (any 2xx, C-3.7) the page asks for nothing
 * more. In Workshop's panel, which has its own Quit, or when the page may
 * not call, nothing is sent and it gives `undefined`.
 */
export async function stopGateway(): Promise<Answer | undefined> {
  if (state !== "live" || mode !== "browser") {
    return undefined;
  }
  const answer = await transport("POST", "/shutdown", null);
  if (answer.status >= 200 && answer.status < 300) {
    state = "inert";
  }
  return answer;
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

/** An answer to Try it, as it came (E-2.4). */
export interface TryAnswer {
  /** The HTTP status; 0 when the Gateway could not be reached. */
  readonly status: number;
  /** The body, as text. */
  readonly body: string;
  /** Its `Content-Type`, or `null`. */
  readonly contentType: string | null;
  /** Its `ETag`, or `null`. */
  readonly etag: string | null;
  /** How long it took, in milliseconds, the body included. */
  readonly ms: number;
  /** The bytes of body received (decision 544). */
  readonly bytes: number;
  /** A redirect, not followed: the browser tells neither its status nor where it leads. */
  readonly redirect?: boolean;
}

/** Headers Try it never sends: the key and the sign-in are never typed (decision 537). */
const NEVER_SENT: readonly string[] = ["authorization", "x-api-key", "cookie"];

/** The methods Try it sends: reading (17.1), and changes and other POSTs asked first (17.2, 17.3). */
const READING: readonly string[] = ["GET", "HEAD"];
const CHANGING: readonly string[] = ["POST", "PUT", "PATCH", "DELETE"];

/** The one route Try it sends whole that could answer as a stream (decision 537, rule 5). */
const CHAT = "/v1/chat/completions";

/**
 * Whether `value`, sent to `address`, asks for a stream: an object whose
 * `stream` is there and not false, or a chat whose `stream` is not false.
 */
function asksForStream(address: string, value: unknown): boolean {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return false;
  }
  const has = Object.hasOwn(value, "stream");
  const stream: unknown = (value as Record<string, unknown>)["stream"];
  const chat = (address.split("?")[0] ?? "") === CHAT;
  return (chat || has) && stream !== false;
}

/**
 * Whether `body` may be sent with `method` to `address`: none on a read; on
 * a change none, or JSON with no key typed (decision 548) that asks for no
 * stream (chats are sent whole).
 */
function sendable(method: string, address: string, body: string | null, writeOnly: readonly string[]): boolean {
  if (body === null) {
    return true;
  }
  if (READING.includes(method)) {
    return false;
  }
  try {
    const value = JSON.parse(body) as unknown;
    return typedKeyAt(value, writeOnly) === null && !asksForStream(address, value);
  } catch {
    return false;
  }
}

/**
 * Whether `address` is a path on the page's own address (not `//host`,
 * `/\host` or another site), with no part that steps to another route
 * (checked again here, whatever built the address).
 */
function ownAddress(address: string): boolean {
  const path = address.split("?")[0] ?? "";
  const steps = path.split("/").some((part) => DOT_PART.test(part));
  // Never stopping the Gateway, and this page with it (decision 537).
  const stops = path === "/shutdown";
  return address.startsWith("/") && !address.startsWith("//") && !address.startsWith("/\\") && !steps && !stops;
}

/** A path part the browser reads as `.` or `..` (`%2e` included): it would step to another route. */
const DOT_PART = /^(\.|%2e){1,2}$/i;

/**
 * Try it's own sender (E-2.4, decision 540), in a browser only: `method
 * address` sent to the page's own address with its cookie, as the page's
 * other calls, but to any route the description lists and Try it allows,
 * `/v1/` routes included (decision 537), never through Workshop's panel.
 * It sends no key header, never shares an answer with another request and
 * keeps nothing, and never follows a redirect; `signal` stops it (Close, or leaving the screen), and then
 * it gives nothing. Each route keeps its own time limits. A 401 signs the
 * page out as S-20.3 says (its alert shows, and the page asks for nothing
 * more); Try it shows the answer itself, with no red notice (decision 546).
 * `undefined` when nothing was sent: in Workshop's panel, when the page may
 * not call, for an address not on the page's own or `/shutdown`, a method
 * other than GET, HEAD, POST, PUT, PATCH and DELETE, or a `body` that is
 * not JSON, holds a typed key (checked again here, whatever built it, with
 * the fields the description marks `writeOnly`, decision 548), asks for a
 * stream (a chat must say `"stream": false`: chats are sent whole, decision
 * 537) or comes with a read. A body is sent as JSON.
 */
export async function tryRoute(
  method: string,
  address: string,
  headers: Readonly<Record<string, string>>,
  signal: AbortSignal,
  body: string | null = null,
  writeOnly: readonly string[] = [],
): Promise<TryAnswer | undefined> {
  const known = READING.includes(method) || CHANGING.includes(method);
  if (state !== "live" || mode !== "browser" || signal.aborted || !ownAddress(address) || !known || !sendable(method, address, body, writeOnly)) {
    return undefined;
  }
  const sent: Record<string, string> = {};
  for (const [name, value] of Object.entries(headers)) {
    if (!NEVER_SENT.includes(name.toLowerCase()) && name.toLowerCase() !== "content-type") {
      sent[name] = value;
    }
  }
  if (body !== null) {
    sent["content-type"] = "application/json";
  }
  const started = performance.now();
  let answer: TryAnswer;
  try {
    const init: RequestInit = { method, credentials: "same-origin", cache: "no-store", redirect: "manual", headers: sent, signal };
    if (body !== null) {
      init.body = body;
    }
    const response = await fetch(address, init);
    const bytes = new Uint8Array(await response.arrayBuffer());
    answer = {
      status: response.status,
      body: new TextDecoder().decode(bytes),
      contentType: response.headers.get("content-type"),
      etag: response.headers.get("etag"),
      ms: performance.now() - started,
      bytes: bytes.length,
    };
    if (response.type === "opaqueredirect") {
      answer = { ...answer, redirect: true };
    }
  } catch {
    answer = { status: 0, body: "", contentType: null, etag: null, ms: performance.now() - started, bytes: 0 };
  }
  if (signal.aborted || state !== "live") {
    return undefined;
  }
  if (answer.status === 401) {
    state = "signed-out";
    setAlert(NOT_SIGNED_IN);
  }
  return answer;
}
