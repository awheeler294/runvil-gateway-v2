// A key typed into a request body (typed-keys.ts; E-2.4, S-2.12; decision
// 548): found wherever it is, by its name, by the description's writeOnly
// mark, or under `headers` or `env`; only "***", null or a `${NAME}`
// reference may stand there; an example body starts with "***" in every
// such place. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { KEEP, starred, typedKeyAt } from "./typed-keys.ts";

test("e2_4_s2_12_a_typed_key_is_found_anywhere_in_a_body", () => {
  // By name, in any case and spelling (only letters and digits compared): ending in key, token, secret(s),
  // password, passwd, credential(s), authorization or bearer.
  const spellings = ["key", "token", "secret", "password", "api_key", "hf_token", "client_secret", "db_password", "API_KEY", "Token"];
  spellings.push("apiKey", "api-key", "x-api-key", "accessToken", "authorization", "Authorization", "bearer", "credentials", "passwd", "secrets", "Api Key");
  spellings.push("api_keys", "tokens", "token_value", "api_key_value", "secret_id", "key_text", "password_hash", "pwd", "passphrase", "jwt", "cookie", "sessionid", "private_key", "AccessKeyId", "user_passwords");
  for (const name of spellings) {
    assert.equal(typedKeyAt({ [name]: "sk-typed" }), `/${name}`, name);
    assert.equal(typedKeyAt({ [name]: KEEP }), null, name);
    assert.equal(typedKeyAt({ [name]: null }), null, name);
    assert.equal(typedKeyAt({ [name]: "${OPENAI_KEY}" }), null, name);
  }
  // Only a whole reference counts; numbers, true/false and other text are keys typed.
  for (const value of ["Bearer ${OPENAI_KEY}", "${}", "${A B}", "$OPENAI_KEY", "", " *** ", 12345, true, ["sk-typed"], { inner: "sk-typed" }]) {
    assert.notEqual(typedKeyAt({ api_key: value }), null, JSON.stringify(value));
  }
  // Names that only look alike are not keys.
  const ordinary = { keys: ["gateway_runtime"], max_tokens: 5, max_completion_tokens: 5, default_max_tokens: 9, first_token_seconds: 3 };
  assert.equal(typedKeyAt({ ...ordinary, keep_alive: 5, keepalive_seconds: 5, author: "x", authors: ["x"] }), null);
  // Deep inside, and in lists: the place is a JSON pointer (`~` and `/` escaped).
  const config = { config: { server: { api_key: KEEP }, endpoint: [{ id: "a", api_key: KEEP }, { id: "b", api_key: "sk-new" }] } };
  assert.equal(typedKeyAt(config), "/config/endpoint/1/api_key");
  assert.equal(typedKeyAt({ "a/b~c": { token: "t" } }), "/a~1b~0c/token");
  // Every value under a name holding header(s) or env, whatever its own name.
  for (const name of ["extra_headers", "env_vars", "environment", "X-Header", "Env"]) {
    assert.equal(typedKeyAt({ [name]: { a: "typed" } }), `/${name}/a`, name);
    assert.equal(typedKeyAt({ [name]: "typed" }), `/${name}`, name);
    assert.equal(typedKeyAt({ [name]: { a: KEEP, b: null } }), null, name);
  }
  assert.equal(typedKeyAt({ headers: { "X-Team": "research" } }), "/headers/X-Team");
  assert.equal(typedKeyAt({ headers: { "X-Team": KEEP, "X-Old": null, "X-Ref": "${TEAM}" } }), null);
  assert.equal(typedKeyAt({ local_model: [{ env: { CUDA_VISIBLE_DEVICES: "0" } }] }), "/local_model/0/env/CUDA_VISIBLE_DEVICES");
  assert.equal(typedKeyAt({ headers: null, env: null }), null);
  // A name the description marks writeOnly, wherever it is.
  assert.equal(typedKeyAt({ value: "sk-ant-typed" }), null);
  assert.equal(typedKeyAt({ value: "sk-ant-typed" }, ["value"]), "/value");
  // A body that is a key itself is refused when its name is unknown only if the description says so.
  assert.equal(typedKeyAt("sk-typed"), null);
  assert.equal(typedKeyAt(null), null);
});

test("e2_4_try_it_example_keys_start_as_stars", () => {
  const example = {
    config: {
      "config-version": 0,
      server: { api_key: "***", trust_loopback: true },
      hf: { token: "${HF_TOKEN_FOR_RUNVIL}" },
      endpoint: [{ id: "openai", api_key: "sk-a-new-key-typed-on-the-page", headers: { "X-Team": "research", "X-Old": null } }],
    },
    value: "sk-ant-api03-new-key-6789",
    max_tokens: 5,
  };
  assert.deepEqual(starred(example, ["value"]), {
    config: {
      "config-version": 0,
      server: { api_key: KEEP, trust_loopback: true },
      hf: { token: KEEP },
      endpoint: [{ id: "openai", api_key: KEEP, headers: { "X-Team": KEEP, "X-Old": null } }],
    },
    value: KEEP,
    max_tokens: 5,
  });
  // A starred example passes the guard as it is.
  assert.equal(typedKeyAt(starred(example, ["value"]), ["value"]), null);
  assert.equal(KEEP, "***");
});
