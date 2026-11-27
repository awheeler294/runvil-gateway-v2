// Reading the settings schema (`GET /admin/schema`, E-2.3) into the rows of
// the Settings reference tab of the API screen (E-2.4, the approved sketch
// sketches/settings-api.html). One group per section, headed as in
// gateway.toml (`[server]`, `[[local_model]]`); a table inside a section or
// an entry is a group of its own after it (`[tools.web_search]`,
// `[local_model.speculative]`); keys outside any section are "Top of the
// file". Each row: the key, its kind in plain words, its meaning,
// "Required", its default (only when there is one, a secret's "none",
// decision 514), its allowed values, "Takes effect: …" (not for a key kept
// with no effect) and the marks for "by hand" (S-2.11), "secret" (S-2.12)
// and "no effect" (S-2.32). A field missing or of another kind reads as "—"
// (S-20.6's rule). The filter keeps a row when every typed word appears in
// its section, key or meaning.

import { DASH, type Mark } from "./api-docs.ts";

/** One key of the settings file. */
export interface SettingRow {
  readonly key: string;
  /** Its kind in plain words: text, true / false, whole number, number, choice, list of …, table. */
  readonly kind: string;
  readonly description: string;
  /** Whether each entry or table must have it (its parent's `required`). */
  readonly required: boolean;
  /** Its default as text, or `null` when the schema gives none (decision 514). */
  readonly defaultValue: string | null;
  /** Its allowed values or range, in words. */
  readonly allowed: string;
  /** "Takes effect: …", or `null` for a key kept with no effect. */
  readonly applies: Mark | null;
  /** By hand, secret, no effect: those that apply, in that order. */
  readonly marks: readonly Mark[];
}

/** One group: a section, a list of entries or a table inside one. */
export interface SettingSection {
  readonly name: string;
  readonly rows: readonly SettingRow[];
}

/** The schema, read. */
export interface SettingsRef {
  readonly sections: readonly SettingSection[];
  /** How many keys in all. */
  readonly total: number;
}

/** The group of the keys outside any section. */
export const TOP = "Top of the file";

/** When a change takes effect (S-2.6's values), in the sketch's words and with its meaning. */
const APPLIES: Readonly<Record<string, readonly [string, string]>> = {
  next_start: ["Next start", "A change takes effect when the Gateway next starts."],
  next_request: ["Next request", "A change takes effect from the next request."],
  apply: ["Apply", "A change takes effect when you press Apply."],
  next_download: ["Next download", "A change takes effect at the next download."],
  next_load: ["Next load", "A change takes effect the next time a model loads."],
};

/** Each kind's words for a list of them. */
const PLURAL: Readonly<Record<string, string>> = {
  text: "text",
  "true / false": "true / false values",
  "whole number": "whole numbers",
  number: "numbers",
  choice: "choices",
  table: "tables",
};

/** `value` as an object's fields, or `undefined`. */
function fields(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>) : undefined;
}

/** A value as the reference shows it: text as it is (`""` when empty), anything else as JSON. */
function shown(value: unknown): string {
  if (typeof value === "string") {
    return value === "" ? '""' : value;
  }
  try {
    return JSON.stringify(value) ?? DASH;
  } catch {
    return DASH;
  }
}

/** The branches of `shape`: its `anyOf`/`oneOf`, or itself. */
function branches(shape: Record<string, unknown>): Record<string, unknown>[] {
  const any = Array.isArray(shape["anyOf"]) ? shape["anyOf"] : Array.isArray(shape["oneOf"]) ? shape["oneOf"] : undefined;
  return any === undefined ? [shape] : any.map(fields).filter((one) => one !== undefined);
}

/** Words joined by " or ", each once; "—" when there are none. */
function either(words: readonly string[]): string {
  const once = [...new Set(words.filter((word) => word !== DASH))];
  return once.length === 0 ? DASH : once.join(" or ");
}

/** The kind of one branch. */
function branchKind(shape: Record<string, unknown>): string {
  if (Array.isArray(shape["enum"])) {
    return "choice";
  }
  const type = shape["type"];
  const types = Array.isArray(type) ? type : [type];
  return either(
    types.map((one) => {
      switch (one) {
        case "string":
          return "text";
        case "boolean":
          return "true / false";
        case "integer":
          return "whole number";
        case "number":
          return "number";
        case "object":
          return "table";
        case "array": {
          const items = fields(shape["items"]);
          const inner = items === undefined ? DASH : kind(items);
          return inner === DASH ? "list" : `list of ${inner.split(" or ").map((word) => PLURAL[word] ?? word).join(" or ")}`;
        }
        default:
          return DASH;
      }
    }),
  );
}

/** A key's kind in plain words. */
function kind(shape: Record<string, unknown>): string {
  return either(branches(shape).map(branchKind));
}

/** A number's range in words, or `null` when it has none. */
function range(shape: Record<string, unknown>): string | null {
  const min = typeof shape["minimum"] === "number" ? shape["minimum"] : undefined;
  const max = typeof shape["maximum"] === "number" ? shape["maximum"] : undefined;
  if (min !== undefined && max !== undefined) {
    return `${min} to ${max}`;
  }
  if (min !== undefined) {
    return `at least ${min}`;
  }
  return max !== undefined ? `at most ${max}` : null;
}

/** "1 character", "n characters". */
function characters(count: number): string {
  return `${count} character${count === 1 ? "" : "s"}`;
}

/** The keys of a table inside a list, in words: "path (text, required, …), scale (number, 0 to 2)". */
function tableWords(shape: Record<string, unknown>): string {
  const required = Array.isArray(shape["required"]) ? shape["required"] : [];
  return Object.entries(fields(shape["properties"]) ?? {})
    .map(([key, value]) => {
      const one = fields(value) ?? {};
      const words = [kind(one)];
      if (required.includes(key)) {
        words.push("required");
      }
      const allowed = either(branches(one).map(branchAllowed));
      if (!["any", "any text", "true, false", DASH].includes(allowed)) {
        words.push(allowed);
      }
      return `${key} (${words.join(", ")})`;
    })
    .join(", ");
}

/** What text may be, in words. */
function textAllowed(shape: Record<string, unknown>): string {
  const parts: string[] = [];
  if (typeof shape["minLength"] === "number") {
    parts.push(`at least ${characters(shape["minLength"])}`);
  }
  if (typeof shape["maxLength"] === "number") {
    parts.push(`at most ${characters(shape["maxLength"])}`);
  }
  if (typeof shape["pattern"] === "string") {
    parts.push(`text matching ${shape["pattern"]}`);
  }
  const not = fields(shape["not"])?.["pattern"];
  if (typeof not === "string") {
    parts.push(`text not matching ${not}`);
  }
  return parts.length === 0 ? "any text" : parts.join(", ");
}

/** What one branch allows, in words. */
function branchAllowed(shape: Record<string, unknown>): string {
  if ("const" in shape) {
    return shown(shape["const"]);
  }
  if (Array.isArray(shape["enum"])) {
    return shape["enum"].map(shown).join(", ");
  }
  switch (shape["type"]) {
    case "string":
      return textAllowed(shape);
    case "boolean":
      return "true, false";
    case "integer":
    case "number":
      return range(shape) ?? "any";
    case "array": {
      const parts: string[] = [];
      if (typeof shape["minItems"] === "number") {
        parts.push(`at least ${shape["minItems"]} items`);
      }
      if (typeof shape["maxItems"] === "number") {
        parts.push(`at most ${shape["maxItems"]} items`);
      }
      // A list holding tables: their keys, since no row describes them.
      const items = fields(shape["items"]);
      const kinds = items === undefined ? [] : branches(items);
      if (kinds.some(isTable)) {
        parts.push(`each ${kinds.map((one) => (isTable(one) ? `a table of ${tableWords(one)}` : kind(one))).join(" or ")}`);
      }
      return parts.length === 0 ? "any" : parts.join(", ");
    }
    case "object":
      return "any";
    default:
      return DASH;
  }
}

/** "Takes effect: …" for `value`, the code name on hover. */
function appliesMark(value: unknown): Mark {
  const known = typeof value === "string" ? APPLIES[value] : undefined;
  if (known === undefined) {
    return { words: `Takes effect: ${DASH}`, code: "x-applies: not given.", kind: "plain" };
  }
  return { words: `Takes effect: ${known[0]}`, code: `x-applies: ${String(value)}. ${known[1]}`, kind: "plain" };
}

/** The row for `key`, described by `value`, in a table whose `required` is `required`. */
function readRow(key: string, value: unknown, required: readonly unknown[]): SettingRow {
  const shape = fields(value);
  if (shape === undefined) {
    return { key, kind: DASH, description: DASH, required: required.includes(key), defaultValue: null, allowed: DASH, applies: null, marks: [] };
  }
  const secret = shape["writeOnly"] === true;
  const noEffect = shape["x-no-effect"] === true;
  const marks: Mark[] = [];
  if (shape["x-changeable"] === false) {
    marks.push({ words: "Edit gateway.toml by hand", code: "x-changeable: false. Changed only by editing gateway.toml (S-2.11).", kind: "plain" });
  }
  if (secret) {
    marks.push({ words: "Secret: never shown", code: 'writeOnly: true. A secret: shown as "***" and never sent back (S-2.12).', kind: "danger" });
  }
  if (noEffect) {
    marks.push({ words: "Kept, no effect", code: "x-no-effect: true. Accepted and kept, with no effect (S-2.32).", kind: "plain" });
  }
  const description = shape["description"];
  return {
    key,
    kind: kind(shape),
    description: typeof description === "string" && description !== "" ? description : DASH,
    required: required.includes(key),
    defaultValue: secret ? "none" : "default" in shape ? shown(shape["default"]) : null,
    allowed: either(branches(shape).map(branchAllowed)),
    applies: noEffect ? null : appliesMark(shape["x-applies"]),
    marks,
  };
}

/** Whether `shape` is a table with keys of its own (a group, not a row). */
function isTable(shape: Record<string, unknown> | undefined): shape is Record<string, unknown> {
  return shape !== undefined && fields(shape["properties"]) !== undefined;
}

/** The groups of the table `shape` named `path`, headed `name`: its own rows, then its tables. */
function readTable(path: string, name: string, shape: Record<string, unknown>): SettingSection[] {
  const properties = fields(shape["properties"]) ?? {};
  const required = Array.isArray(shape["required"]) ? shape["required"] : [];
  const rows: SettingRow[] = [];
  const inner: SettingSection[] = [];
  for (const [key, value] of Object.entries(properties)) {
    const table = fields(value);
    if (isTable(table)) {
      inner.push(...readTable(`${path}.${key}`, `[${path}.${key}]`, table));
    } else {
      rows.push(readRow(key, value, required));
    }
  }
  return [{ name, rows }, ...inner];
}

/** A `GET /admin/schema` answer, read; `undefined` when it has no properties. */
export function readSettings(value: unknown): SettingsRef | undefined {
  const properties = fields(fields(value)?.["properties"]);
  if (properties === undefined) {
    return undefined;
  }
  const required = fields(value)?.["required"];
  const top: SettingRow[] = [];
  const groups: SettingSection[] = [];
  for (const [key, one] of Object.entries(properties)) {
    const shape = fields(one);
    const items = shape?.["type"] === "array" ? fields(shape["items"]) : undefined;
    if (isTable(shape)) {
      groups.push(...readTable(key, `[${key}]`, shape));
    } else if (isTable(items)) {
      groups.push(...readTable(key, `[[${key}]]`, items));
    } else {
      top.push(readRow(key, one, Array.isArray(required) ? required : []));
    }
  }
  const sections = [{ name: TOP, rows: top }, ...groups].filter((section) => section.rows.length > 0);
  return { sections, total: sections.reduce((sum, section) => sum + section.rows.length, 0) };
}

/** The line under a row's meaning: "Required · Default: … · Allowed: …". */
export function settingLine(row: SettingRow): string {
  const parts: string[] = [];
  if (row.required) {
    parts.push("Required");
  }
  if (row.defaultValue !== null) {
    parts.push(`Default: ${row.defaultValue}`);
  }
  parts.push(`Allowed: ${row.allowed}`);
  return parts.join(" · ");
}

/** Whether every word typed in `filter` appears in `section`, `row`'s key or its meaning. */
export function settingMatches(section: string, row: SettingRow, filter: string): boolean {
  const words = filter.toLowerCase().split(/\s+/).filter((word) => word !== "");
  const hay = `${section} ${row.key} ${row.description}`.toLowerCase();
  return words.every((word) => hay.includes(word));
}

/** The groups of `ref` with only the rows `filter` keeps; groups left empty go. */
export function filteredSettings(ref: SettingsRef, filter: string): SettingSection[] {
  return ref.sections
    .map((section) => ({ name: section.name, rows: section.rows.filter((row) => settingMatches(section.name, row, filter)) }))
    .filter((section) => section.rows.length > 0);
}
