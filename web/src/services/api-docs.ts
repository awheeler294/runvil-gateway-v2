// Reading the Gateway's API description (`GET /openapi.json`, E-2.1, E-2.2)
// into the rows the API screen shows (E-2.4, the approved sketch
// sketches/settings-api.html): the routes grouped by tag in the document's
// order; each route's method, path, name, description, sign-in (decision
// 518), marks in plain words with the code name on hover, parameters,
// example request and answers by status. A field missing or of another kind
// reads as "—" and never breaks the list (S-20.6's rule). The filter keeps a
// route when every typed word appears in its method, path, name, group or
// description. Each route also gets Try it's verdict and boxes (try-it.ts).

import { type TryBody, type TryBox, type Verdict, tryBody, tryBoxes, tryItFor } from "./try-it.ts";

/** What a field that cannot be read shows. */
export const DASH = "—";

/** What the refusal's answer shows when the document gives no example (the sketch's). */
export const ERROR_SAMPLE = '{\n  "error": {\n    "message": "…",\n    "type": "invalid_request_error",\n    "code": "…"\n  }\n}';

/**
 * How a route is signed in to (decision 518): the key or the Settings
 * page's sign-in; no key at all (`/health`); no key from a program on this
 * computer (S-3.2's keyless routes); or not readable.
 */
export type SignIn = "key" | "open" | "keyless-here" | "cookie-only" | "unknown";

/** A mark's look: the sketch's colours. */
export type MarkKind = "staged" | "once" | "restart" | "danger" | "plain" | "open";

/** One mark, in plain words; `code` is the code name and its meaning, shown on hover. */
export interface Mark {
  readonly words: string;
  readonly code: string;
  readonly kind: MarkKind;
}

/** One parameter. */
export interface Param {
  readonly name: string;
  /** "in the address", "after ?", "header", "cookie", or "—". */
  readonly where: string;
  readonly required: boolean;
  readonly description: string;
  readonly example: string;
}

/** One answer, by status. */
export interface AnswerRow {
  /** As the document has it: `200`, `default`, … */
  readonly status: string;
  /** Its button's words: the status, or "refusal or failure" for `default`. */
  readonly label: string;
  readonly description: string;
  /** Its example, as text; `null` when there is none to show. */
  readonly body: string | null;
  /** Whether the answer has no body at all ("No body."). */
  readonly noBody: boolean;
}

/** One route. */
export interface RouteRow {
  /** `<METHOD> <path>`, unique in the document. */
  readonly key: string;
  readonly method: string;
  readonly path: string;
  /** Its name for programs (`operationId`). */
  readonly name: string;
  readonly group: string;
  readonly description: string;
  readonly signIn: SignIn;
  readonly marks: readonly Mark[];
  readonly parameters: readonly Param[];
  /** The example request body, as text, or `null`. */
  readonly request: string | null;
  readonly answers: readonly AnswerRow[];
  /** Whether it gets Try it, and how, or why not (try-it.ts). */
  readonly tryIt: Verdict;
  /** Try it's boxes for what it takes. */
  readonly boxes: readonly TryBox[];
  /** Try it's request body box, or `null` when it takes no JSON body. */
  readonly body: TryBody | null;
}

/** One group: a tag of the document and its routes. */
export interface Group {
  readonly name: string;
  readonly routes: readonly RouteRow[];
}

/** The description, read. */
export interface ApiDoc {
  /** `info.version`: the Gateway's version. */
  readonly version: string;
  /** The OpenAPI version as major.minor, such as `3.1`. */
  readonly openapi: string;
  readonly groups: readonly Group[];
  /** How many routes in all. */
  readonly total: number;
}

/** The methods an OpenAPI path item may hold, in lower case. */
const METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];

/** Where a parameter goes, in plain words. */
const WHERE: Readonly<Record<string, string>> = {
  path: "in the address",
  query: "after ?",
  header: "header",
  cookie: "cookie",
};

/** The sign-in words (decision 518). */
const SIGN_IN: Readonly<Record<SignIn, string>> = {
  key: "The Gateway's key (Authorization: Bearer or x-api-key), or the Settings page's sign-in",
  open: "No key needed",
  "keyless-here": "No key needed from a program on this computer; otherwise the key or sign-in",
  "cookie-only": "Only the Settings page's sign-in, in a browser opened from the tray; the key alone is refused",
  unknown: DASH,
};

/** `value` as an object's fields, or `undefined`. */
function fields(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
}

/** `value` when it is text that is not empty, else "—". */
function text(value: unknown): string {
  return typeof value === "string" && value !== "" ? value : DASH;
}

/** An example as text: text as it is, anything else as JSON (`indent` spaces). */
function exampleText(value: unknown, indent: number): string | null {
  if (value === undefined) {
    return null;
  }
  if (typeof value === "string") {
    return value;
  }
  try {
    return JSON.stringify(value, null, indent) ?? null;
  } catch {
    return null;
  }
}

/** The first media type's example of `content`, as text, or `null`. */
function contentExample(content: Record<string, unknown> | undefined, indent: number): string | null {
  const first = content === undefined ? undefined : Object.values(content)[0];
  return exampleText(fields(first)?.["example"], indent);
}

/** The sign-in words for `kind`. */
export function signInWords(kind: SignIn): string {
  return SIGN_IN[kind];
}

/** How the route with `security` is signed in to. */
function signIn(security: unknown): SignIn {
  if (!Array.isArray(security)) {
    return "unknown";
  }
  if (security.length === 0) {
    return "open";
  }
  // The page's sign-in alone (S-21.2): the log routes and the request monitor.
  const cookieOnly = security.every((one) => {
    const entry = fields(one);
    return entry !== undefined && Object.keys(entry).length === 1 && "cookie" in entry;
  });
  if (cookieOnly) {
    return "cookie-only";
  }
  const optional = security.some((one) => {
    const entry = fields(one);
    return entry !== undefined && Object.keys(entry).length === 0;
  });
  return optional ? "keyless-here" : "key";
}

/** The marks of `op` (E-2.2), in the sketch's order and words. */
function marks(op: Record<string, unknown>, kind: SignIn): Mark[] {
  const found: Mark[] = [];
  const applies = op["x-applies"];
  if (applies === "staged") {
    found.push({ words: "Waits for Apply", code: "x-applies: staged. The change waits in the orange bar until you press Apply.", kind: "staged" });
  } else if (applies === "at_once") {
    found.push({ words: "Changes at once", code: "x-applies: at_once. It changes something straight away.", kind: "once" });
  }
  if (op["x-restart"] === true) {
    found.push({ words: "May need a restart", code: "x-restart: true. A change it makes can need a restart.", kind: "restart" });
  }
  if (op["x-destructive"] === true) {
    found.push({
      words: "Deletes or stops something",
      code: "x-destructive: true. It deletes files or data, throws away waiting changes, cancels work or stops the Gateway.",
      kind: "danger",
    });
  }
  if (op["x-this-computer-only"] === true) {
    found.push({ words: "This computer only", code: "x-this-computer-only: true. Refused from another computer.", kind: "plain" });
  }
  if (kind === "open") {
    found.push({ words: "No key needed", code: "No key or sign-in needed (S-3.2).", kind: "open" });
  }
  return found;
}

/** One parameter, or `undefined` when it is not an object. */
function readParam(value: unknown): Param | undefined {
  const param = fields(value);
  if (param === undefined) {
    return undefined;
  }
  const where = param["in"];
  return {
    name: text(param["name"]),
    where: typeof where === "string" ? (WHERE[where] ?? DASH) : DASH,
    required: param["required"] === true,
    description: text(param["description"]),
    example: exampleText(param["example"], 0) ?? DASH,
  };
}

/** The answers of `responses`, by status. */
function readAnswers(responses: unknown): AnswerRow[] {
  const all = fields(responses);
  if (all === undefined) {
    return [];
  }
  return Object.entries(all).flatMap(([status, value]) => {
    const answer = fields(value);
    if (answer === undefined) {
      return [];
    }
    const content = fields(answer["content"]);
    const example = contentExample(content, 2);
    const refusal = status === "default";
    return [
      {
        status,
        label: refusal ? "refusal or failure" : status,
        description: text(answer["description"]),
        body: example ?? (refusal && content !== undefined ? ERROR_SAMPLE : null),
        noBody: content === undefined,
      },
    ];
  });
}

/** The route `method path` read from `op`; `schemas` are the document's named shapes. */
function readRoute(method: string, path: string, op: Record<string, unknown>, schemas: unknown): RouteRow {
  const tags = op["tags"];
  const group = Array.isArray(tags) ? text(tags[0]) : DASH;
  const kind = signIn(op["security"]);
  const parameters = Array.isArray(op["parameters"]) ? op["parameters"] : [];
  const upper = method.toUpperCase();
  return {
    key: `${upper} ${path}`,
    method: upper,
    path,
    name: text(op["operationId"]),
    group,
    description: text(op["description"]),
    signIn: kind,
    marks: marks(op, kind),
    parameters: parameters.map(readParam).filter((param) => param !== undefined),
    request: contentExample(fields(fields(op["requestBody"])?.["content"]), 2),
    answers: readAnswers(op["responses"]),
    tryIt: tryItFor(upper, path, op, schemas),
    boxes: tryBoxes(op),
    body: tryBody(op, schemas),
  };
}

/** The document's `openapi` field as major.minor, such as `3.1`, or "—". */
function openapiVersion(value: unknown): string {
  const found = typeof value === "string" ? /^(\d+\.\d+)/.exec(value) : null;
  return found?.[1] ?? DASH;
}

/** A `GET /openapi.json` answer, read; `undefined` when it has no paths. */
export function readApiDoc(value: unknown): ApiDoc | undefined {
  const doc = fields(value);
  const paths = fields(doc?.["paths"]);
  if (doc === undefined || paths === undefined) {
    return undefined;
  }
  const rows: RouteRow[] = [];
  const schemas = fields(doc["components"])?.["schemas"];
  for (const [path, item] of Object.entries(paths)) {
    const methods = fields(item) ?? {};
    for (const [method, op] of Object.entries(methods)) {
      const operation = fields(op);
      if (METHODS.includes(method) && operation !== undefined) {
        rows.push(readRoute(method, path, operation, schemas));
      }
    }
  }
  // The document's tag order, then any other tag as first met, "—" last.
  const order: string[] = [];
  for (const tag of Array.isArray(doc["tags"]) ? doc["tags"] : []) {
    const name = fields(tag)?.["name"];
    if (typeof name === "string" && name !== "" && !order.includes(name)) {
      order.push(name);
    }
  }
  for (const row of rows) {
    if (row.group !== DASH && !order.includes(row.group)) {
      order.push(row.group);
    }
  }
  order.push(DASH);
  const groups = order.map((name) => ({ name, routes: rows.filter((row) => row.group === name) })).filter((group) => group.routes.length > 0);
  return { version: text(fields(doc["info"])?.["version"]), openapi: openapiVersion(doc["openapi"]), groups, total: rows.length };
}

/** Whether every word typed in `filter` appears in `route`'s method, path, name, group or description. */
export function matches(route: RouteRow, filter: string): boolean {
  const words = filter.toLowerCase().split(/\s+/).filter((word) => word !== "");
  const hay = `${route.method} ${route.path} ${route.name} ${route.group} ${route.description}`.toLowerCase();
  return words.every((word) => hay.includes(word));
}

/** The groups of `doc` with only the routes `filter` keeps; groups left empty go. */
export function filtered(doc: ApiDoc, filter: string): Group[] {
  return doc.groups
    .map((group) => ({ name: group.name, routes: group.routes.filter((route) => matches(route, filter)) }))
    .filter((group) => group.routes.length > 0);
}
