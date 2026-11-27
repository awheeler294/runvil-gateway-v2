// A key typed into a request body, which Try it never sends (E-2.4,
// S-2.12; the owner's decision 537 and decision 548): a key is never typed
// on this page. Names are compared in lower case with only their letters and
// digits kept (`x-api-key`, `apiKey` and `api_key` alike). A key's place in
// a body is a field the API description marks `writeOnly`, a field whose
// name ends, starts or holds a key's word (KEY_ENDINGS, KEY_STARTS,
// KEY_PARTS below; never plain "token" or "auth" inside a name, and a few
// ordinary names kept so), and every value under a name holding header or
// env (`headers`, `extra_headers`, `env`, `environment`: hidden like keys,
// decision 402). tests/typed-keys-guard.test.ts checks that no ordinary
// field of the Gateway's own bodies is read so.
// Only "***" (keep the current key), null or a whole `${NAME}` reference
// may stand there. Example bodies start with "***" in each such place. In
// core so that Try it's sender (api.ts `tryRoute`) checks again itself,
// whatever built the body.

/** What a key's place may hold to keep the current key. */
export const KEEP = "***";

/** A whole `${NAME}` reference to a value kept elsewhere. */
const REFERENCE = /^\$\{[A-Za-z_][A-Za-z0-9_]*\}$/;

/** How a key's name may end, once normalised. */
const KEY_ENDINGS: readonly string[] = [
  "key",
  "keys",
  "token",
  "tokens",
  "password",
  "passwords",
  "pwd",
  "pass",
  "passphrase",
  "secret",
  "secrets",
  "credential",
  "credentials",
];

/** How a key's name may start, once normalised. */
const KEY_STARTS: readonly string[] = ["key", "token", "secret", "password"];

/** What a key's name may hold anywhere, once normalised (never plain "token" or "auth": max_tokens, author). */
const KEY_PARTS: readonly string[] = ["secret", "passw", "credential", "bearer", "apikey", "privatekey", "accesskey", "cookie", "jwt", "sessionid", "authorization"];

/**
 * Ordinary names the rule above would catch: the caches' names to clear
 * (`keys`) and token counts (`max_tokens`, `default_max_tokens`,
 * `max_completion_tokens`); tests/typed-keys-guard.test.ts keeps the
 * Gateway's own body fields ordinary.
 */
function ordinary(plain: string): boolean {
  return plain === "keys" || plain.endsWith("maxtokens") || plain.endsWith("completiontokens");
}

/** `name` in lower case with only its letters and digits. */
function normalised(name: string): string {
  return name.toLowerCase().replace(/[^a-z0-9]/g, "");
}

/** Whether a field named `name` holds a key; `writeOnly` names the fields the description marks so. */
export function namesAKey(name: string, writeOnly: readonly string[]): boolean {
  const plain = normalised(name);
  if (writeOnly.some((marked) => normalised(marked) === plain)) {
    return true;
  }
  if (plain === "" || ordinary(plain)) {
    return false;
  }
  return KEY_ENDINGS.some((end) => plain.endsWith(end)) || KEY_STARTS.some((start) => plain.startsWith(start)) || KEY_PARTS.some((part) => plain.includes(part));
}

/** Whether every value under a field named `name` is hidden like a key (headers, env). */
export function hidesValues(name: string): boolean {
  const plain = normalised(name);
  return plain.includes("header") || plain.includes("env");
}

/** Whether `value` may stand in a key's place. */
function allowed(value: unknown): boolean {
  return value === null || value === KEEP || (typeof value === "string" && REFERENCE.test(value));
}

/** `name` as a part of a JSON pointer. */
function part(name: string): string {
  return name.replaceAll("~", "~0").replaceAll("/", "~1");
}

/** The pointer of the first key typed in `value` at `at`; `hidden` when `value` is in a key's place. */
function find(value: unknown, at: string, hidden: boolean, writeOnly: readonly string[]): string | null {
  if (Array.isArray(value)) {
    for (const [index, one] of value.entries()) {
      const found = find(one, `${at}/${index}`, hidden, writeOnly);
      if (found !== null) {
        return found;
      }
    }
    return null;
  }
  if (value !== null && typeof value === "object") {
    for (const [name, one] of Object.entries(value)) {
      const keyPlace = hidden || namesAKey(name, writeOnly) || hidesValues(name);
      const found = find(one, `${at}/${part(name)}`, keyPlace, writeOnly);
      if (found !== null) {
        return found;
      }
    }
    return null;
  }
  return hidden && !allowed(value) ? at : null;
}

/**
 * Where a key is typed in the body `value` (a JSON pointer, such as
 * `/endpoint/1/api_key`), or `null` when there is none; `writeOnly` names
 * the fields the description marks `writeOnly`.
 */
export function typedKeyAt(value: unknown, writeOnly: readonly string[] = []): string | null {
  return find(value, "", false, writeOnly);
}

/** `value` with "***" in every key's place that holds anything but null. */
function star(value: unknown, hidden: boolean, writeOnly: readonly string[]): unknown {
  if (Array.isArray(value)) {
    return value.map((one) => star(one, hidden, writeOnly));
  }
  if (value !== null && typeof value === "object") {
    return Object.fromEntries(
      Object.entries(value).map(([name, one]) => [name, star(one, hidden || namesAKey(name, writeOnly) || hidesValues(name), writeOnly)]),
    );
  }
  return hidden && value !== null ? KEEP : value;
}

/** The example body `value` as Try it starts it: "***" in every key's place (decision 548). */
export function starred(value: unknown, writeOnly: readonly string[] = []): unknown {
  return star(value, false, writeOnly);
}
