// The key guard against the Gateway's own description (src/core/typed-keys.ts;
// E-2.4, S-2.12; decision 548): of every field name a request body may hold
// (the committed docs/openapi.json's request bodies and examples, and the
// settings file's shape docs/config.schema.json, which `PUT /admin/config`
// takes), only the real keys are read as keys, and only `headers` and `env`
// hide every value under them; so a broader rule never stops an ordinary
// field such as max_tokens or keepalive_seconds. A name added to the
// description that the rule reads as a key fails here until it is written
// down. Node's own test runner.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { hidesValues, namesAKey } from "../src/core/typed-keys.ts";

type Json = Record<string, unknown>;

const openapi = JSON.parse(readFileSync(new URL("../../docs/openapi.json", import.meta.url), "utf8")) as Json;
const settings = JSON.parse(readFileSync(new URL("../../docs/config.schema.json", import.meta.url), "utf8")) as Json;

function fields(value: unknown): Json | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Json) : undefined;
}

/** `shape`, or the shape it names: a component of the description, or the settings file's shape. */
function resolved(shape: unknown): Json | undefined {
  const found = fields(shape);
  const reference = found?.["$ref"];
  if (reference === "/admin/schema") {
    return settings;
  }
  if (typeof reference === "string") {
    const name = /^#\/components\/schemas\/(.+)$/.exec(reference)?.[1];
    return name === undefined ? undefined : fields(fields(fields(openapi["components"])?.["schemas"])?.[name]);
  }
  return found;
}

/** Every field name in `shape` and the shapes it names, with whether it is marked writeOnly. */
function shapeNames(shape: unknown, seen: Set<unknown>, names: Map<string, boolean>): void {
  const here = resolved(shape);
  if (here === undefined || seen.has(here)) {
    return;
  }
  seen.add(here);
  for (const [name, field] of Object.entries(fields(here["properties"]) ?? {})) {
    names.set(name, (names.get(name) ?? false) || resolved(field)?.["writeOnly"] === true);
    shapeNames(field, seen, names);
  }
  for (const inner of ["items", "additionalProperties"]) {
    shapeNames(here[inner], seen, names);
  }
  for (const list of ["anyOf", "oneOf", "allOf", "prefixItems"]) {
    const many = here[list];
    for (const one of Array.isArray(many) ? many : []) {
      shapeNames(one, seen, names);
    }
  }
}

/** Every field name in an example value. */
function exampleNames(value: unknown, names: Map<string, boolean>): void {
  if (Array.isArray(value)) {
    value.forEach((one) => exampleNames(one, names));
    return;
  }
  for (const [name, one] of Object.entries(fields(value) ?? {})) {
    names.set(name, names.get(name) ?? false);
    exampleNames(one, names);
  }
}

/** Every field name a request body may hold, with whether the description marks it writeOnly. */
function bodyNames(): Map<string, boolean> {
  const names = new Map<string, boolean>();
  const seen = new Set<unknown>();
  for (const item of Object.values(fields(openapi["paths"]) ?? {})) {
    for (const op of Object.values(fields(item) ?? {})) {
      const media = fields(fields(fields(fields(op)?.["requestBody"])?.["content"])?.["application/json"]);
      shapeNames(media?.["schema"], seen, names);
      exampleNames(media?.["example"], names);
    }
  }
  return names;
}

test("e2_4_s2_12_the_key_guard_reads_only_real_keys_in_the_gateways_own_bodies", () => {
  const names = bodyNames();
  assert.ok(names.size > 150, `${names.size} names`);
  // Ordinary fields that only look alike are among them, and stay ordinary.
  for (const ordinary of ["default_max_tokens", "first_token_seconds", "keepalive_seconds", "keys", "keep_loaded", "cache_type_k"]) {
    assert.ok(names.has(ordinary), ordinary);
  }
  const writeOnly = [...names].filter(([, marked]) => marked).map(([name]) => name);
  assert.deepEqual(writeOnly.sort(), ["api_key", "token", "value"]);
  // Read as keys by name alone: exactly the real ones.
  const byName = [...names.keys()].filter((name) => namesAKey(name, [])).sort();
  // `tokens` is `POST /detokenize`'s list of token numbers (milestone 19.10), read as a key all the same.
  assert.deepEqual(byName, ["api_key", "token", "tokens"], "a field read as a key needs writing down here");
  // With the description's writeOnly marks: those too, and nothing else.
  assert.deepEqual([...names.keys()].filter((name) => namesAKey(name, writeOnly)).sort(), ["api_key", "token", "tokens", "value"]);
  // Every value hidden: only under headers and env.
  assert.deepEqual([...names.keys()].filter(hidesValues).sort(), ["env", "headers"]);
  // The spellings the rule must refuse, whatever a body calls them.
  for (const spelling of ["apiKey", "api-key", "x-api-key", "accessToken", "authorization", "bearer", "credentials", "passwd", "password", "secrets", "api_keys", "tokens", "token_value", "api_key_value", "secret_id", "key_text", "password_hash", "pwd", "passphrase", "jwt", "cookie", "sessionid", "private_key", "AccessKeyId", "user_passwords"]) {
    assert.ok(namesAKey(spelling, []), spelling);
  }
  // Ordinary names that only look alike stay ordinary.
  for (const ordinary of ["max_tokens", "max_completion_tokens", "author", "keepalive_seconds", "keys", "default_max_tokens"]) {
    assert.ok(!namesAKey(ordinary, []), ordinary);
  }
  for (const spelling of ["extra_headers", "env_vars", "environment"]) {
    assert.ok(hidesValues(spelling), spelling);
  }
});
