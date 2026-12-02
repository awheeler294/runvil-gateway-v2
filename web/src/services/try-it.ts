// Which routes of the API description get Try it (E-2.4; PLAN-TRY-IT.md,
// "Which routes get Try it: the rule"; the owner's decision 537 and
// decisions 540 to 552), and the boxes Try it shows for what a route takes.
// Checked in this order, failing closed (anything it cannot read gives
// none):
// 1. a fixed list with no Try it: stopping the Gateway, the routes whose
//    input is a key, the one whose answer is a new key (S-3.16), and the
//    Hugging Face relay's HEAD, which reaches Hugging Face as its GET (a
//    file answer) does;
// 2. a required parameter or required body field marked `writeOnly` (a key
//    route no one listed);
// 3. an answer that is a stream that never ends, on a route with no body;
// 4. an answer that is a file (decision 552);
// 5. otherwise offered: GET and HEAD are reading (decision 543); any other
//    method is changing, red when marked `x-destructive`, light when
//    `x-applies` is `none`, ask when `staged` or `at_once`, and none when
//    the mark is missing or unknown.
// A header marked `writeOnly`, and `Authorization`, `x-api-key` and
// `Cookie`, never get a box: a key is never typed on this page. The
// revision and `If-Match` start empty (the revision is filled from the
// page's own read, decision 547), `dry_run` is a tick box, and a JSON body
// starts from the route's example with "***" in every key's place
// (decision 548, core/typed-keys.ts). A body on a route that may answer as a
// stream (the chat) is sent whole (milestone 17.3; try-request.ts).

import { objectOf } from "./fields.ts";
import { starred } from "../core/typed-keys.ts";

/** How an offered route is sent. */
export type TryKind = "reading" | "ask" | "red" | "light";

/** A route's verdict: offered with a kind, or none with the reason shown. */
export type Verdict = { readonly offered: true; readonly kind: TryKind } | { readonly offered: false; readonly reason: string };

/** The reasons shown in the dashed box of a route with no Try it. */
export const NO_TRY = {
  stops: "No Try it here: this stops the Gateway, and this page with it.",
  key: "No Try it here: what this route takes is a key, and keys are never typed on this page.",
  newKey: "No Try it here: its answer holds a new key, and keys are never shown on this page.",
  endless: "No Try it here: this answer is a stream that never ends.",
  file: "No Try it here: this answer is a file, not something to read here.",
  changes: "No Try it here: this page can't tell what it changes.",
  takes: "No Try it here: this page can't tell what this route takes.",
} as const;

/** Where a box's value goes. */
export type Place = "path" | "query" | "header";

/** One box Try it shows for what a route takes. */
export interface TryBox {
  /** `<place>:<name>`, unique in the route. */
  readonly id: string;
  readonly name: string;
  readonly place: Place;
  readonly required: boolean;
  /** The first sentence of its description, or "". */
  readonly help: string;
  /** What it starts with: the route's example, or "" (always "" for a key). */
  readonly value: string;
  /** A key: no box, only the line saying it is left out. */
  readonly secret: boolean;
}

/** The routes with no Try it, whatever their marks say (rule 1). */
const FIXED: Readonly<Record<string, string>> = {
  "POST /shutdown": NO_TRY.stops,
  "GET /auth": NO_TRY.key,
  "PUT /admin/secrets/{name}": NO_TRY.key,
  "PUT /admin/hf/token": NO_TRY.key,
  "POST /admin/endpoints/{id}": NO_TRY.key,
  // Its answer is the only place a new named key is shown (S-3.16).
  "POST /admin/api-keys": NO_TRY.newKey,
  "HEAD /admin/hf/relay/{tag}/{path}": NO_TRY.file,
};

/** Headers that carry the Gateway's key or sign-in: never a box, never sent. */
export const KEY_HEADERS: readonly string[] = ["authorization", "x-api-key", "cookie"];

/** Answers that are files (rule 4). */
const FILE_TYPES: readonly string[] = ["*/*", "application/octet-stream", "application/zip"];

/** Where a parameter may be, as the description writes it. */
const PLACES: readonly string[] = ["path", "query", "header", "cookie"];

/** `shape`, or the shape it names in `schemas` (`#/components/schemas/<name>`). */
function resolved(shape: unknown, schemas: unknown): Record<string, unknown> | undefined {
  const found = objectOf(shape);
  const reference = found?.["$ref"];
  if (typeof reference !== "string") {
    return found;
  }
  const name = /^#\/components\/schemas\/(.+)$/.exec(reference)?.[1];
  return name === undefined ? undefined : objectOf(objectOf(schemas)?.[name]);
}

/** Whether a parameter is marked `writeOnly`, on itself or on its shape. */
function writeOnly(param: Record<string, unknown>): boolean {
  return param["writeOnly"] === true || objectOf(param["schema"])?.["writeOnly"] === true;
}

/** The parameters of `op`, or `undefined` when they cannot be read. */
function params(op: Record<string, unknown>): Record<string, unknown>[] | undefined {
  const list = op["parameters"] ?? [];
  if (!Array.isArray(list)) {
    return undefined;
  }
  const read = list.map((one) => objectOf(one));
  return read.every((one) => one !== undefined) ? read : undefined;
}

/** Whether a required parameter or required body field of `op` is a key (rule 2). */
function takesAKey(op: Record<string, unknown>, list: readonly Record<string, unknown>[], schemas: unknown): boolean {
  if (list.some((param) => param["required"] === true && writeOnly(param))) {
    return true;
  }
  const content = objectOf(objectOf(op["requestBody"])?.["content"]);
  for (const media of Object.values(content ?? {})) {
    const body = resolved(objectOf(media)?.["schema"], schemas);
    const required = body?.["required"];
    const properties = objectOf(body?.["properties"]);
    if (Array.isArray(required) && properties !== undefined) {
      for (const name of required) {
        if (typeof name === "string" && resolved(properties[name], schemas)?.["writeOnly"] === true) {
          return true;
        }
      }
    }
  }
  return false;
}

/** The media types of `op`'s answers: all of them, and those of its successes. */
function answerTypes(responses: Record<string, unknown>): { all: string[]; success: string[] } {
  const all: string[] = [];
  const success: string[] = [];
  for (const [status, answer] of Object.entries(responses)) {
    const types = Object.keys(objectOf(objectOf(answer)?.["content"]) ?? {});
    all.push(...types);
    if (/^2\d\d$/.test(status)) {
      success.push(...types);
    }
  }
  return { all, success };
}

/** The verdict for `method path`, described by `op`, its named shapes in `schemas`. */
export function tryItFor(method: string, path: string, op: unknown, schemas: unknown): Verdict {
  const fixed = FIXED[`${method} ${path}`];
  if (fixed !== undefined) {
    return { offered: false, reason: fixed };
  }
  const operation = objectOf(op);
  const responses = objectOf(operation?.["responses"]);
  const list = operation === undefined ? undefined : params(operation);
  if (operation === undefined || responses === undefined || list === undefined) {
    return { offered: false, reason: NO_TRY.takes };
  }
  const unreadable = list.some((param) => param["required"] === true && (typeof param["name"] !== "string" || !PLACES.includes(String(param["in"]))));
  if (unreadable) {
    return { offered: false, reason: NO_TRY.takes };
  }
  if (takesAKey(operation, list, schemas)) {
    return { offered: false, reason: NO_TRY.key };
  }
  const types = answerTypes(responses);
  if (operation["requestBody"] === undefined && types.all.includes("text/event-stream")) {
    return { offered: false, reason: NO_TRY.endless };
  }
  if (types.success.some((type) => FILE_TYPES.includes(type))) {
    return { offered: false, reason: NO_TRY.file };
  }
  if (method === "GET" || method === "HEAD") {
    return { offered: true, kind: "reading" };
  }
  const applies = operation["x-applies"];
  if (applies !== "none" && applies !== "staged" && applies !== "at_once") {
    return { offered: false, reason: NO_TRY.changes };
  }
  if (operation["x-destructive"] === true) {
    return { offered: true, kind: "red" };
  }
  return { offered: true, kind: applies === "none" ? "light" : "ask" };
}

/** The boxes that start empty whatever the example: filled from the page's read, or left empty (the sketch's). */
const START_EMPTY: readonly string[] = ["query:revision", "header:If-Match"];

/** Routes whose boxes start empty whatever the example, by operation id: the status's `model` names one model, and the whole status is what Try it should read. */
const START_EMPTY_ON: Readonly<Record<string, readonly string[]>> = { get_status: ["query:model"] };

/** Whether `box` is the dry run's tick box. */
export function isDryRun(box: TryBox): boolean {
  return box.place === "query" && box.name === "dry_run";
}

/** Try it's request body: its example as first shown, and the field names marked `writeOnly`. */
export interface TryBody {
  /** The example, pretty-printed, with "***" in every key's place; "{}" when there is none. */
  readonly example: string;
  /** The names of the fields the description marks `writeOnly`, anywhere in the body. */
  readonly writeOnly: readonly string[];
  /** Sent whole: the route may answer as a stream (the chat), so `"stream": false` is sent (decision 537, rule 5). */
  readonly whole: boolean;
}

/** The names of fields marked `writeOnly` in `shape` and the shapes it names; `seen` stops loops. */
function writeOnlyNames(shape: unknown, schemas: unknown, seen: Set<unknown>, found: Set<string>): void {
  const here = resolved(shape, schemas);
  if (here === undefined || seen.has(here)) {
    return;
  }
  seen.add(here);
  for (const [name, field] of Object.entries(objectOf(here["properties"]) ?? {})) {
    if (resolved(field, schemas)?.["writeOnly"] === true) {
      found.add(name);
    }
    writeOnlyNames(field, schemas, seen, found);
  }
  for (const inner of ["items", "additionalProperties"]) {
    writeOnlyNames(here[inner], schemas, seen, found);
  }
  for (const list of ["anyOf", "oneOf", "allOf"]) {
    const many = here[list];
    for (const one of Array.isArray(many) ? many : []) {
      writeOnlyNames(one, schemas, seen, found);
    }
  }
}

/** The JSON body `op` takes, as Try it starts it; `null` when it takes none. */
export function tryBody(op: unknown, schemas: unknown): TryBody | null {
  const media = objectOf(objectOf(objectOf(objectOf(op)?.["requestBody"])?.["content"])?.["application/json"]);
  if (media === undefined) {
    return null;
  }
  const found = new Set<string>();
  writeOnlyNames(media["schema"], schemas, new Set(), found);
  const writeOnly = [...found];
  const example = media["example"];
  const whole = answerTypes(objectOf(objectOf(op)?.["responses"]) ?? {}).all.includes("text/event-stream");
  return { example: example === undefined ? "{}" : JSON.stringify(starred(example, writeOnly), null, 2), writeOnly, whole };
}

/** `text`'s first sentence (up to the first ". "), or "" for none. */
function firstSentence(text: unknown): string {
  if (typeof text !== "string") {
    return "";
  }
  const end = text.indexOf(". ");
  return end === -1 ? text : text.slice(0, end + 1);
}

/** An example as box text: text as it is, a number or true/false as written, else "". */
function exampleValue(value: unknown): string {
  if (typeof value === "string") {
    return value;
  }
  return typeof value === "number" || typeof value === "boolean" ? String(value) : "";
}

/** The boxes for what `op` takes in the address, after `?` and in headers. */
export function tryBoxes(op: unknown): TryBox[] {
  const operation = objectOf(op);
  const list = operation === undefined ? undefined : params(operation);
  const boxes: TryBox[] = [];
  const emptied = START_EMPTY_ON[String(operation?.["operationId"])] ?? [];
  for (const param of list ?? []) {
    const name = param["name"];
    const place = param["in"];
    if (typeof name !== "string" || (place !== "path" && place !== "query" && place !== "header")) {
      continue;
    }
    const secret = writeOnly(param) || (place === "header" && KEY_HEADERS.includes(name.toLowerCase()));
    boxes.push({
      id: `${place}:${name}`,
      name,
      place,
      required: place === "path" || param["required"] === true,
      help: firstSentence(param["description"]),
      value: secret || START_EMPTY.includes(`${place}:${name}`) || emptied.includes(`${place}:${name}`) || (place === "query" && name === "dry_run") ? "" : exampleValue(param["example"]),
      secret,
    });
  }
  return boxes;
}
