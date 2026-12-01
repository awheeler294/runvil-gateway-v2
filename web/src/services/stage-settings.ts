// Staging the whole settings (S-20.21, S-2.7, E-1.1, E-1.2): the page's
// one way to stage a change through `PUT /admin/config`, first used by the
// Model folders screen and meant for feature 35's screens.
//
// Before each staging it reads `GET /admin/config-pending`; when an edit is
// staged the change is made on its `config`, else on `GET /admin/config`'s,
// so earlier staged changes are never lost. The revision sent
// (`?revision=`, which Workshop's panel can send) is always the first
// read's: an edit someone stages between the two reads makes the Gateway
// refuse this one (412) rather than have it overwritten.
//
// Only the one value changed is rewritten. The rest of the document goes
// back as the very text the Gateway sent, byte for byte, so nothing else
// can change on the way: saved keys stay `"***"`, `${NAME}` references and
// hidden header values stay as read, and numbers keep their form (`1.0`
// stays `1.0`, an integer past 2^53 keeps its digits), which a round trip
// through JSON.parse and JSON.stringify would not keep.
//
// A 412 reads the staged edit and the settings again and is said in
// S-20.21's words; any other refusal is given back for the screen to show
// (decision 526). After a staging the changes bar asks again.

import type { Answer } from "../core/bridge.ts";
import type { PathOf } from "../core/api.ts";
import { report, send, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { askAgain } from "../core/poll.ts";
import { changes } from "./changes.ts";
import type { StageOutcome } from "./endpoints.ts";
import type { ConfigAnswer, PendingConfig } from "../types/api.ts";
import { at, filled, loose } from "./fields.ts";
import { STALE, readRefusal } from "./refusals.ts";

export { STALE };

/** The routes (S-2.6, S-2.7, S-2.8). */
export const CONFIG = "/admin/config";
export const PENDING = "/admin/config-pending";

/** Where a value is in the settings document: its keys, from the top. */
export type KeyPath = readonly [string, ...string[]];

/** Gives the new value for the value as read (`undefined` when not written); `undefined`: nothing to change. */
export type Change = (current: unknown) => unknown;

/** What a staging gave: as a connection's, or nothing to change (nothing sent). */
export type SettingsOutcome = StageOutcome | { readonly kind: "unchanged" };

/** What the stager needs: the page's own, or a test's. */
export interface StageSettingsDeps {
  send<M extends "GET" | "PUT">(method: M, path: PathOf<M>, body: string | null): Promise<Answer | undefined>;
  /** Reads an answer as S-20.6 says (notices, banner, S-20.3); its JSON, or `undefined`. */
  report(answer: Answer | undefined): unknown;
  /** After a staging: the changes bar and the settings are asked again. */
  staged(): void | Promise<void>;
  /** After a 412: the staged edit and the settings are read again (S-20.21). */
  stale(): void;
  /** Shows S-20.6's notice for an answer that is not the one expected. */
  unreadable(): void;
}

/** Stages changes of the whole settings. */
export interface SettingsStager {
  /** Stages `change` of the value at `path`, every other byte of the document as read. */
  stage(path: KeyPath, change: Change): Promise<SettingsOutcome>;
}

// ---- The document's text: finding a value without rewriting the rest ----

/** A member of an object in JSON text: its key and where its value starts and ends. */
interface Member {
  readonly key: string;
  readonly start: number;
  readonly end: number;
}

/** Raised by the scan when the text is not JSON. */
class NotJson extends Error {}

const SPACE = new Set([" ", "\t", "\n", "\r"]);

/** A number or `true`, `false`, `null`. */
const LITERAL = /^(?:-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null)$/;

function skip(text: string, from: number): number {
  let i = from;
  while (i < text.length && SPACE.has(text.charAt(i))) {
    i += 1;
  }
  return i;
}

/** The end of the string starting at `from` (a `"`). */
function stringEnd(text: string, from: number): number {
  let i = from + 1;
  while (i < text.length) {
    const c = text.charAt(i);
    if (c === "\\") {
      i += 2;
    } else if (c === '"') {
      return i + 1;
    } else {
      i += 1;
    }
  }
  throw new NotJson();
}

/** The members of the object starting at `from` (a `{`), and where its `}` is. */
function members(text: string, from: number): { list: Member[]; close: number } {
  const list: Member[] = [];
  let i = skip(text, from + 1);
  if (text.charAt(i) === "}") {
    return { list, close: i };
  }
  for (;;) {
    if (text.charAt(i) !== '"') {
      throw new NotJson();
    }
    const keyEnd = stringEnd(text, i);
    const key = JSON.parse(text.slice(i, keyEnd)) as string;
    i = skip(text, keyEnd);
    if (text.charAt(i) !== ":") {
      throw new NotJson();
    }
    const start = skip(text, i + 1);
    const end = valueEnd(text, start);
    list.push({ key, start, end });
    i = skip(text, end);
    if (text.charAt(i) === "}") {
      return { list, close: i };
    }
    if (text.charAt(i) !== ",") {
      throw new NotJson();
    }
    i = skip(text, i + 1);
  }
}

/** The end of the JSON value starting at `from`. */
function valueEnd(text: string, from: number): number {
  const c = text.charAt(from);
  if (c === '"') {
    return stringEnd(text, from);
  }
  if (c === "{") {
    return members(text, from).close + 1;
  }
  if (c === "[") {
    let i = skip(text, from + 1);
    if (text.charAt(i) === "]") {
      return i + 1;
    }
    for (;;) {
      i = skip(text, valueEnd(text, i));
      if (text.charAt(i) === "]") {
        return i + 1;
      }
      if (text.charAt(i) !== ",") {
        throw new NotJson();
      }
      i = skip(text, i + 1);
    }
  }
  let i = from;
  while (i < text.length && !SPACE.has(text.charAt(i)) && !",]}".includes(text.charAt(i))) {
    i += 1;
  }
  if (!LITERAL.test(text.slice(from, i))) {
    throw new NotJson();
  }
  return i;
}

/** The member named `key` (the last, as JSON.parse takes it). */
function find(list: readonly Member[], key: string): Member | undefined {
  return list.filter((member) => member.key === key).at(-1);
}

/** Sets the value at `path` in the object starting at `from`. */
function setIn(text: string, from: number, path: KeyPath, value: string): string {
  const [key, ...rest] = path;
  const { list, close } = members(text, from);
  const found = find(list, key);
  if (found !== undefined) {
    if (rest.length === 0) {
      return text.slice(0, found.start) + value + text.slice(found.end);
    }
    if (text.charAt(found.start) !== "{") {
      throw new NotJson();
    }
    return setIn(text, found.start, rest as unknown as KeyPath, value);
  }
  const inner = rest.reduceRight((made, name) => `{${JSON.stringify(name)}:${made}}`, value);
  const member = `${JSON.stringify(key)}:${inner}`;
  const last = list.at(-1);
  return last === undefined ? text.slice(0, close) + member + text.slice(close) : `${text.slice(0, last.end)},${member}${text.slice(last.end)}`;
}

/**
 * The object's JSON `text` with the value at `path` replaced by the JSON
 * `value` (added where it is not written yet), every other byte as it was;
 * `undefined` when `text` is not a JSON object or a value on the way is not
 * one.
 */
export function setAt(text: string, path: KeyPath, value: string): string | undefined {
  try {
    const start = skip(text, 0);
    if (text.charAt(start) !== "{" || skip(text, valueEnd(text, start)) !== text.length) {
      return undefined;
    }
    return setIn(text, start, path, value);
  } catch {
    return undefined;
  }
}

/** The text of the `config` object in an answer's JSON text, or `undefined`. */
function configText(body: string): string | undefined {
  try {
    const start = skip(body, 0);
    if (body.charAt(start) !== "{") {
      return undefined;
    }
    const found = find(members(body, start).list, "config");
    return found === undefined || body.charAt(found.start) !== "{" ? undefined : body.slice(found.start, found.end);
  } catch {
    return undefined;
  }
}

/** The value at `path` in `value`, or `undefined`. */
function valueAt(value: unknown, path: KeyPath): unknown {
  return path.reduce<unknown>((place, key) => at(place, key), value);
}

// ---- Staging ----

/** The document's text to build on, its value, and the first read's revision; `undefined`: the reason is shown. */
async function readBase(deps: StageSettingsDeps): Promise<{ text: string; config: unknown; revision: string } | undefined> {
  const pendingAnswer = await deps.send("GET", PENDING, null);
  const pending = deps.report(pendingAnswer);
  if (pending === undefined || pendingAnswer === undefined) {
    return undefined;
  }
  const staged = loose<PendingConfig>(pending);
  const revision = filled(staged.revision);
  if (revision === null) {
    deps.unreadable();
    return undefined;
  }
  let answer = pendingAnswer;
  let value = pending;
  if (staged.pending !== true) {
    const read = await deps.send("GET", CONFIG, null);
    const config = deps.report(read);
    if (config === undefined || read === undefined) {
      return undefined;
    }
    answer = read;
    value = config;
  }
  const text = configText(answer.body);
  if (text === undefined) {
    deps.unreadable();
    return undefined;
  }
  return { text, config: loose<ConfigAnswer | PendingConfig>(value).config, revision };
}

/** A stager on `deps`. */
export function settingsStager(deps: StageSettingsDeps): SettingsStager {
  return {
    async stage(path, change) {
      const base = await readBase(deps);
      if (base === undefined) {
        return { kind: "failed" };
      }
      // A copy, so the change never reaches what was read.
      const current = valueAt(base.config, path);
      const next = change(current === undefined ? undefined : (JSON.parse(JSON.stringify(current)) as unknown));
      if (next === undefined) {
        return { kind: "unchanged" };
      }
      const config = setAt(base.text, path, JSON.stringify(next));
      if (config === undefined) {
        deps.unreadable();
        return { kind: "failed" };
      }
      const put = `${CONFIG}?revision=${encodeURIComponent(base.revision)}` as const;
      const answer = await deps.send("PUT", put, `{"config":${config}}`);
      if (answer !== undefined && answer.status === 200) {
        await deps.staged();
        return { kind: "staged" };
      }
      const refusal = readRefusal(answer);
      if (refusal === undefined) {
        deps.report(answer);
        return { kind: "failed" };
      }
      if (refusal.status === 412) {
        deps.stale();
        return { kind: "stale", message: STALE };
      }
      return { kind: "refused", refusal };
    },
  };
}

/** The page's stager. */
export const settings: SettingsStager = settingsStager({
  send,
  report,
  async staged() {
    askAgain(CONFIG);
    await changes.refresh();
  },
  stale() {
    void changes.refresh();
    void changes.review();
    askAgain(CONFIG);
  },
  unreadable: () => notify("error", unreadable(200)),
});
