// A refusal of a settings call (S-20.20, S-20.21, E-1.5): the error
// envelope (C-11.1) read with its code and the places its problems point
// at (`/api_key`, `/base_url`, `/models/<n>`), so the screen can show it
// where decision 455 says: under the key box when it is open, else as a
// red notice. Nothing is staged by a refusal, and a typed key is never
// shown back (the Gateway never puts one in a message).

import type { Answer } from "../core/bridge.ts";
import { at, list, objectOf, text } from "./fields.ts";

export type { Answer };

/** S-20.21's words after a 412 `config_revision_stale`. */
export const STALE = "The settings changed since you opened this. Check your change and save again.";

/** One problem of a refusal, and the place in the request it points at (`""` for the whole). */
export interface Problem {
  readonly pointer: string;
  readonly message: string;
}

/** A refused call, as the screens use it. */
export interface Refusal {
  readonly status: number;
  /** `error.code`, or `""`. */
  readonly code: string;
  /** `error.message`, always shown as text. */
  readonly message: string;
  readonly problems: readonly Problem[];
}

/** Whether `contentType` is a JSON media type. */
function isJson(contentType: string | null): boolean {
  const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
  return type === "application/json" || type.endsWith("+json");
}

/** The JSON of `answer`'s body when it is JSON, else `undefined`; shows nothing. */
export function jsonBody(answer: Answer | undefined): unknown {
  if (answer === undefined || !isJson(answer.contentType)) {
    return undefined;
  }
  try {
    return JSON.parse(answer.body) as unknown;
  } catch {
    return undefined;
  }
}

/**
 * The refusal in `answer`: an error status (400 or more, not 401, which is
 * S-20.3's) with the envelope and its message; else `undefined`, and the
 * answer is for the page's own reading (S-20.6).
 */
export function readRefusal(answer: Answer | undefined): Refusal | undefined {
  if (answer === undefined || answer.status < 400 || answer.status === 401) {
    return undefined;
  }
  const error = at(jsonBody(answer), "error");
  const message = at(error, "message");
  if (typeof message !== "string") {
    return undefined;
  }
  const problems = list(at(error, "errors"))
    .filter((problem) => objectOf(problem) !== undefined)
    .map((problem) => ({ pointer: text(at(problem, "pointer"), ""), message: text(at(problem, "message"), "") }));
  return { status: answer.status, code: text(at(error, "code"), ""), message, problems };
}

/** Whether a problem of `refusal` is about the key (`/api_key`). */
export function pointsAtKey(refusal: Refusal): boolean {
  return refusal.problems.some((problem) => problem.pointer === "/api_key");
}

/** Where a refusal is shown (decision 455): under the key box when it is open, else as a red notice. */
export function shownIn(keyBoxOpen: boolean): "key-box" | "notice" {
  return keyBoxOpen ? "key-box" : "notice";
}
