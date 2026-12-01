// Reading the Gateway's answers field by field (decision 456): a field that
// is missing or of another kind reads as empty, so one bad entry never
// breaks a list.

/** `value[key]` when `value` is an object (not a list). */
export function at(value: unknown, key: string): unknown {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)[key]
    : undefined;
}

/** `value` when it is an object (not a list), else `undefined`. */
export function objectOf(value: unknown): Record<string, unknown> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

/** `value` when it is text, else `fallback`. */
export function text<T>(value: unknown, fallback: T): string | T {
  return typeof value === "string" ? value : fallback;
}

/** `value` when it is text that is not empty, else `null`. */
export function filled(value: unknown): string | null {
  return typeof value === "string" && value !== "" ? value : null;
}

/** `value` when it is a whole number above 0, else `null`. */
export function positive(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value > 0 ? value : null;
}

/** `value` as a list (empty when it is not one). */
export function list(value: unknown): unknown[] {
  return Array.isArray(value) ? value : [];
}

/**
 * A reply's fields named as the Gateway documents them (`T` is a type made
 * from `docs/openapi.json`, `web/src/types/api.ts`): `tsc` checks each name
 * read, while every value stays unchecked (`unknown`) until the reader has
 * validated it, since an answer can be malformed (decision 456).
 */
export type Loose<T> = { readonly [K in keyof T]?: unknown };

/** `value`'s fields as `Loose<T>` (none when it is not an object). */
export function loose<T>(value: unknown): Loose<T> {
  return (objectOf(value) ?? {}) as Loose<T>;
}
