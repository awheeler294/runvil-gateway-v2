// Try it's request and answer (E-2.4; decisions 542, 544, 545 and 546):
// the boxes made into the address and headers sent, and an answer made into
// what Try it shows.
//
// In an address box `/` is sent as it is (so `org/repo:Q4_K_M` works) and
// the rest is encoded; a part that is `.` or `..` is never sent, since the
// browser would step to another route with it, and Send rests while an
// address box is empty. Only filled query boxes and headers are sent, and
// never a key header. The answer shows its status in plain words, the time
// taken, its Content-Type, size and ETag only, and its body as text (JSON
// pretty-printed, with no colours) or "No body."; a 401 shows S-20.3's box,
// a 404 the Gateway's message in the amber box, another refusal its message
// in the red box.
//
// For a changing route (milestone 17.2): the body box is read as JSON and
// sent pretty-printed, exactly as "Are you sure?" shows it; a key typed in
// it is found (core/typed-keys.ts, decision 548) and never sent. Its answer
// adds the sketch's boxes: a 422's list of what to fix, a 412's "Read
// again", a 428's "Fill it in", "Staged: …" (decision 549 on `/docs`) and
// "Dry run: …".
//
// Chats are sent whole (milestone 17.3; the owner's decision 537, rule 5): a
// body asking for a stream is never sent, and a chat with no `stream` is
// sent with `"stream": false`, as "Are you sure?" shows it.

import { type TryAnswer, THIS_COMPUTER_ONLY, envelopeMessage, parsed } from "../core/api.ts";
import { UNREACHABLE } from "../core/notices.ts";
import { typedKeyAt } from "../core/typed-keys.ts";
import { at, list, objectOf, text } from "./fields.ts";
import { KEY_HEADERS, type TryBox } from "./try-it.ts";

/** The body box's id among the values typed. */
export const BODY_ID = "body";

/** What Try it sends: the address (with its query) and the headers. */
export interface Built {
  readonly address: string;
  readonly headers: Readonly<Record<string, string>>;
  /** Whether it can be sent: every address box filled, no part `.` or `..`. */
  readonly ready: boolean;
}

/** The box shown with a 401 (the sketch's words). */
export const SIGNED_OUT_WHY =
  "You're not signed in to this page any more, so the Gateway refused it. Open Settings again from the tray, then try again. (No key is asked for here.)";

/** An answer as Try it shows it. */
export interface ShownAnswer {
  /** "200 OK", "418", "No answer". */
  readonly status: string;
  readonly tone: "ok" | "warn" | "err";
  /** The status in plain words, or "". */
  readonly plain: string;
  /** "12 ms". */
  readonly ms: string;
  /** Content-Type, the bytes received and ETag (when there is one), as label and value. */
  readonly facts: readonly (readonly [string, string])[];
  /** The body as shown, or `null` for "No body.". */
  readonly body: string | null;
  /** The box under the status: S-20.3's for a 401, the Gateway's message for a refusal, a change's words. */
  readonly why: Why | null;
}

/** The box under an answer's status. */
export interface Why {
  readonly tone: "err" | "amber" | "good";
  readonly words: string;
  /** A 422's list of what to fix: the place each problem points at, and its message. */
  readonly items?: readonly { readonly pointer: string; readonly message: string }[];
  /** "Read again" or "Fill it in" (fills the revision box again), then the words after it. */
  readonly link?: { readonly label: string; readonly after: string };
}

/** What Try it sent, for a changing route's answer. */
export interface Change {
  /** The route stages its change (`x-applies: staged`). */
  readonly staged: boolean;
  /** It was a dry run. */
  readonly dry: boolean;
  /** On the `/docs` page, which has no changes bar. */
  readonly onDocs: boolean;
}

/** The words after a staged change, on the API screen (the sketch's). */
export const STAGED_SCREEN = "Staged: it waits in the orange bar at the top until you press Apply.";

/** The words after a staged change, on `/docs` (decision 549). */
export const STAGED_DOCS = "Staged: it waits for Apply on the Settings page.";

/** The words after a dry run (the sketch's). */
export const DRY_RUN_DONE = "Dry run: nothing was changed. This is what the review would show.";

/** The body box, read. */
export interface BuiltBody {
  /** What is sent: the JSON pretty-printed; `null` when it is not JSON. */
  readonly text: string | null;
  /** "This is not valid JSON yet: …", or `null`. */
  readonly error: string | null;
  /** Where a key is typed (a JSON pointer), or `null`. */
  readonly keyAt: string | null;
  /** It asks for a stream (`stream` other than false): never sent (decision 537, rule 5). */
  readonly streamed: boolean;
}

/** The line when a body asks for a stream (decision 537, rule 5). */
export const SENT_WHOLE = "Chats are sent whole here: set stream to false.";

/** `value`'s fields when it is a JSON object, else `undefined`. */
function objectFields(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
}

/**
 * The body box's `typed` text read; `writeOnly` names the fields marked so.
 * A body asking for a stream is never sent; on a route sent `whole` (the
 * chat), an object with no `stream` gets `"stream": false`, shown and sent.
 */
export function buildBody(typed: string, writeOnly: readonly string[], whole = false): BuiltBody {
  let value: unknown;
  try {
    value = JSON.parse(typed) as unknown;
  } catch (error) {
    const why = error instanceof Error ? error.message : String(error);
    return { text: null, error: `This is not valid JSON yet: ${why}`, keyAt: null, streamed: false };
  }
  const object = objectFields(value);
  if (whole && object !== undefined && !Object.hasOwn(object, "stream")) {
    value = { ...object, stream: false };
  }
  const streamed = object !== undefined && Object.hasOwn(object, "stream") && object["stream"] !== false;
  return { text: JSON.stringify(value, null, 2), error: null, keyAt: typedKeyAt(value, writeOnly), streamed };
}

/** The line when a key was typed in the body (the sketch's, decision 548). */
export function notSentKey(where: string): string {
  return `Not sent: ${where} looks like a key. Keys are never typed here: leave it as "***" to keep the current key, or change keys elsewhere on this page.`;
}

/** The statuses with plain words (the sketch's), and their standard names. */
const WORDS: Readonly<Record<number, readonly [string, string]>> = {
  200: ["OK", "Done."],
  202: ["Accepted", "Accepted."],
  400: ["Bad Request", "The request is malformed."],
  401: ["Unauthorized", "Not signed in."],
  404: ["Not Found", "Not found."],
  412: ["Precondition Failed", "The settings changed since you opened this."],
  422: ["Unprocessable Content", "Refused: nothing was changed."],
  428: ["Precondition Required", "The revision is missing."],
};

/** Other statuses' standard names. */
const NAMES: Readonly<Record<number, string>> = {
  201: "Created",
  204: "No Content",
  206: "Partial Content",
  301: "Moved Permanently",
  302: "Found",
  304: "Not Modified",
  403: "Forbidden",
  405: "Method Not Allowed",
  406: "Not Acceptable",
  408: "Request Timeout",
  409: "Conflict",
  410: "Gone",
  413: "Content Too Large",
  415: "Unsupported Media Type",
  429: "Too Many Requests",
  500: "Internal Server Error",
  501: "Not Implemented",
  502: "Bad Gateway",
  503: "Service Unavailable",
  504: "Gateway Timeout",
};

/** The statuses shown amber. */
const AMBER: readonly number[] = [404, 412, 428];

/** `value` in an address: each part between `/` encoded; `undefined` when a part is `.` or `..`. */
function addressPart(value: string): string | undefined {
  const parts = value.split("/");
  if (parts.some((part) => part === "." || part === "..")) {
    return undefined;
  }
  return parts.map(encodeURIComponent).join("/");
}

/** The request for the route at `path` from its `boxes` and the `values` typed (by box id). */
export function buildRequest(path: string, boxes: readonly TryBox[], values: Readonly<Record<string, string>>): Built {
  let address = path;
  let ready = true;
  const query: string[] = [];
  const headers: Record<string, string> = {};
  for (const box of boxes) {
    const value = (values[box.id] ?? "").trim();
    if (box.place === "path") {
      const part = addressPart(value);
      if (value === "" || part === undefined) {
        ready = false;
      }
      address = address.replace(`{${box.name}}`, part ?? encodeURIComponent(value));
    } else if (value === "" || box.secret) {
      continue;
    } else if (box.place === "query") {
      query.push(`${encodeURIComponent(box.name)}=${encodeURIComponent(value)}`);
    } else if (!KEY_HEADERS.includes(box.name.toLowerCase())) {
      headers[box.name] = value;
    }
  }
  return { address: query.length === 0 ? address : `${address}?${query.join("&")}`, headers, ready };
}

/** Whether `contentType` is a JSON media type. */
function isJson(contentType: string | null): boolean {
  const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
  return type === "application/json" || type.endsWith("+json");
}

/** The body as shown: JSON pretty-printed, anything else as it came; `null` for none. */
function bodyText(answer: TryAnswer): string | null {
  if (answer.body === "") {
    return null;
  }
  const value = isJson(answer.contentType) ? parsed(answer.body) : undefined;
  return value === undefined ? answer.body : JSON.stringify(value, null, 2);
}

/** A changing route's box under the status, if its answer has one of its own. */
function changeWhy(answer: TryAnswer, change: Change): Why | null {
  if (answer.status >= 200 && answer.status < 300) {
    if (change.dry) {
      return { tone: "good", words: DRY_RUN_DONE };
    }
    return change.staged ? { tone: "good", words: change.onDocs ? STAGED_DOCS : STAGED_SCREEN } : null;
  }
  if (answer.status === 412) {
    return {
      tone: "amber",
      words: "Someone (another window, Workshop or a program) changed the settings after this page read them, so nothing was changed.",
      link: { label: "Read again", after: ", check, and send again." },
    };
  }
  if (answer.status === 428) {
    return { tone: "amber", words: "The revision box is empty.", link: { label: "Fill it in", after: " and send again." } };
  }
  if (answer.status === 422) {
    const problems = list(at(at(isJson(answer.contentType) ? parsed(answer.body) : undefined, "error"), "errors"))
      .filter((problem) => objectOf(problem) !== undefined)
      .map((problem) => ({ pointer: text(at(problem, "pointer"), "") || "(the whole body)", message: text(at(problem, "message"), "") }));
    if (problems.length > 0) {
      return { tone: "err", words: "The Gateway refused the change and staged nothing. What to fix:", items: problems };
    }
  }
  return null;
}

/** The box under the status, if any. */
function why(answer: TryAnswer): ShownAnswer["why"] {
  if (answer.status === 401) {
    return { tone: "err", words: SIGNED_OUT_WHY };
  }
  if (answer.status < 400) {
    return null;
  }
  const message = envelopeMessage(isJson(answer.contentType) ? parsed(answer.body) : undefined);
  const tone = answer.status === 404 ? "amber" : "err";
  if (message !== undefined) {
    return { tone, words: message };
  }
  return answer.status === 403 ? { tone, words: THIS_COMPUTER_ONLY } : null;
}

/** `answer` as Try it shows it; `change` when it answers a changing route. */
export function shownAnswer(answer: TryAnswer, change?: Change): ShownAnswer {
  const ms = `${Math.round(answer.ms)} ms`;
  if (answer.redirect === true) {
    return { status: "Redirect", tone: "warn", plain: "A redirect to another address: not followed here.", ms, facts: [], body: null, why: null };
  }
  if (answer.status === 0) {
    return { status: "No answer", tone: "err", plain: UNREACHABLE, ms, facts: [], body: null, why: null };
  }
  const words = WORDS[answer.status];
  const name = words?.[0] ?? NAMES[answer.status];
  const facts: (readonly [string, string])[] = [
    ["Content-Type", answer.contentType ?? "—"],
    ["Bytes received", String(answer.bytes)],
  ];
  if (answer.etag !== null) {
    facts.push(["ETag", answer.etag]);
  }
  let tone: ShownAnswer["tone"] = "err";
  if (answer.status < 300) {
    tone = "ok";
  } else if (answer.status < 400 || AMBER.includes(answer.status)) {
    tone = "warn";
  }
  return {
    status: name === undefined ? String(answer.status) : `${answer.status} ${name}`,
    tone,
    plain: words?.[1] ?? "",
    ms,
    facts,
    body: bodyText(answer),
    why: (change === undefined ? null : changeWhy(answer, change)) ?? why(answer),
  };
}
