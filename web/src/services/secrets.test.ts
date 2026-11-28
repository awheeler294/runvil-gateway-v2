// The Secrets screen's parts behind the scenes (secrets.ts; S-20.23,
// S-20.29, S-17.8, S-2.3, S-2.12): its rows read from four answers field by
// field, and each save staged by the route S-20.23 names, the key only in
// that call's body: never in an address, the browser's storage, a log or
// anything the service keeps. Node's own test runner.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { type SecretsDeps, readSecrets, secretsService, withoutKey } from "./secrets.ts";

type Answer = NonNullable<Awaited<ReturnType<SecretsDeps["send"]>>>;

function json(status: number, body: unknown): Answer {
  return { status, body: JSON.stringify(body), contentType: "application/json" };
}

const ENDPOINTS = {
  revision: "r1",
  supported: {},
  endpoints: [
    { id: "openai", protocol: "openai", base_url: "https://api.openai.com/v1", status: "set", hint: "sk-…a1b2", models: [{ name: "gpt", upstream: "gpt-4.1" }] },
    { id: "groq", protocol: "openai", base_url: "https://g", status: "missing", hint: null, models: [{ name: "groq/llama", upstream: "llama" }, { name: "groq/qwen", upstream: "qwen" }] },
    { id: "anthropic", protocol: "anthropic", base_url: "https://a", status: "reenter", hint: null, models: [] },
  ],
};

const HF = { revision: "r1", status: "set", hint: "hf_…7Kq2", source: "stored", stored: "set" };

const CONFIG = {
  revision: "r1",
  config: {
    endpoint: [{ id: "openai", api_key: "***" }, { id: "groq", api_key: "${GROQ_KEY}" }, { id: "anthropic" }],
    tools: { web_search: { provider: "brave", api_key: "${BRAVE_API_KEY}" } },
    hf: {},
  },
  settings: {
    "tools.web_search.api_key": { default: null, source: "file", applies: "next_request", changeable: true, status: "set", hint: "BSA…x41" },
  },
};

const ENV = {
  variables: [
    { name: "BRAVE_API_KEY", set: true, hint: "BSA…x41", used_by: ["tools.web_search.api_key"] },
    { name: "GROQ_KEY", set: false, hint: null, used_by: ["endpoint.groq.api_key"] },
    { name: "OLD", set: true, hint: "••••", used_by: [] },
  ],
};

function row(over: Record<string, unknown>): Record<string, unknown> {
  return { models: [], variable: null, byEnvironment: false, savedKept: false, ...over };
}

test("s20_23_the_rows_are_every_connection_the_hf_token_and_the_web_search_key", () => {
  const read = readSecrets({ endpoints: ENDPOINTS, hfToken: HF, config: CONFIG, env: ENV });
  assert.deepEqual(read.rows, [
    row({ kind: "connection", id: "openai", status: "set", hint: "sk-…a1b2", models: ["gpt"], offer: "replace" }),
    row({ kind: "connection", id: "groq", status: "missing", hint: null, models: ["groq/llama", "groq/qwen"], variable: "GROQ_KEY", offer: "add" }),
    row({ kind: "connection", id: "anthropic", status: "reenter", hint: null, offer: "replace" }),
    row({ kind: "hf", id: "hf", status: "set", hint: "hf_…7Kq2", offer: "replace" }),
    row({ kind: "web_search", id: "web_search", status: "set", hint: "BSA…x41", variable: "BRAVE_API_KEY", offer: "replace" }),
  ]);
  assert.equal(read.hfRevision, "r1");
  assert.deepEqual(read.variables, [
    { name: "BRAVE_API_KEY", set: true, hint: "BSA…x41", usedBy: ["tools.web_search.api_key"] },
    { name: "GROQ_KEY", set: false, hint: null, usedBy: ["endpoint.groq.api_key"] },
    { name: "OLD", set: true, hint: "••••", usedBy: [] },
  ]);
  assert.deepEqual(
    withoutKey(read.rows).map((one) => one.id),
    ["groq"],
    "＋ Add a key offers only the rows without a key",
  );
});

test("s20_23_the_web_search_row_shows_only_when_web_search_is_set_up", () => {
  const none = { ...CONFIG, config: { endpoint: [], tools: {} } };
  assert.deepEqual(readSecrets({ config: none }).rows, []);
  const plain = { ...CONFIG, config: { tools: { web_search: { provider: "brave" } } }, settings: {} };
  assert.deepEqual(readSecrets({ config: plain }).rows, [row({ kind: "web_search", id: "web_search", status: "missing", hint: null, offer: "add" })]);
});

test("s20_23_s17_8_the_hf_token_set_by_hf_token_offers_no_box_and_says_when_a_saved_one_is_kept", () => {
  const env = { ...HF, source: "environment", stored: "missing", hint: "hf_…Zp81" };
  assert.deepEqual(readSecrets({ hfToken: env }).rows, [
    row({ kind: "hf", id: "hf", status: "set", hint: "hf_…Zp81", byEnvironment: true, offer: null }),
  ]);
  for (const stored of ["set", "reenter"]) {
    assert.equal(readSecrets({ hfToken: { ...env, stored } }).rows[0]?.savedKept, true, stored);
  }
  const none = readSecrets({ hfToken: { revision: "r2", status: "missing", hint: null, source: null, stored: "missing" } });
  assert.deepEqual(none.rows, [row({ kind: "hf", id: "hf", status: "missing", hint: null, offer: "add" })]);
  const reference = readSecrets({ hfToken: { ...HF, source: "file" }, config: { config: { hf: { token: "${MY_HF}" } }, settings: {} } });
  assert.equal(reference.rows[0]?.variable, "MY_HF", "a ${NAME} in gateway.toml");
  assert.deepEqual(withoutKey([...readSecrets({ hfToken: { ...env, status: "missing", hint: null } }).rows]), [], "HF_TOKEN decides: nothing to add");
});

test("s20_23_s2_12_answers_read_field_by_field_and_a_bad_one_gives_no_rows", () => {
  for (const bad of [undefined, null, 3, [], {}, { endpoints: "x" }]) {
    assert.deepEqual(readSecrets({ endpoints: bad, hfToken: bad, config: bad, env: bad }), { rows: [], variables: [], hfRevision: null }, JSON.stringify(bad));
  }
  const odd = readSecrets({
    endpoints: { endpoints: [null, { id: "" }, { id: "x", status: "weird", hint: 3, models: [null, { name: 2 }, { name: "m" }] }] },
    env: { variables: [null, { name: "" }, { name: "A", set: "yes", hint: 1, used_by: [2, "b"] }] },
    config: { config: { endpoint: [{ id: "x", api_key: "${A" }] }, settings: {} },
  });
  assert.deepEqual(odd.rows, [row({ kind: "connection", id: "x", status: "missing", hint: null, models: ["m"], offer: "add" })]);
  assert.deepEqual(odd.variables, [{ name: "A", set: false, hint: null, usedBy: ["b"] }]);
});

// ---- Saving ----

/** The browser's storage, cookies and log, watched: a key must never reach them. */
function watchKeeping(): { touched: string[]; restore: () => void } {
  const touched: string[] = [];
  const store = (name: string) => ({
    getItem: () => null,
    setItem: (...args: unknown[]) => touched.push(`${name}.setItem ${JSON.stringify(args)}`),
    removeItem: () => undefined,
    clear: () => undefined,
    key: () => null,
    length: 0,
  });
  const saved: Record<string, PropertyDescriptor | undefined> = {};
  const fakes: Record<string, unknown> = {
    localStorage: store("localStorage"),
    sessionStorage: store("sessionStorage"),
    indexedDB: { open: (...args: unknown[]) => touched.push(`indexedDB.open ${JSON.stringify(args)}`) },
    document: {
      set cookie(value: string) {
        touched.push(`cookie ${value}`);
      },
      get cookie() {
        return "";
      },
    },
  };
  for (const [name, fakeValue] of Object.entries(fakes)) {
    saved[name] = Object.getOwnPropertyDescriptor(globalThis, name);
    Object.defineProperty(globalThis, name, { value: fakeValue, configurable: true, writable: true });
  }
  const logs = ["log", "info", "warn", "error", "debug"] as const;
  const kept = logs.map((level) => console[level]);
  for (const level of logs) {
    console[level] = (...args: unknown[]) => touched.push(`console.${level} ${JSON.stringify(args)}`);
  }
  return {
    touched,
    restore() {
      logs.forEach((level, i) => {
        console[level] = kept[i] as (typeof console)[typeof level];
      });
      for (const [name, descriptor] of Object.entries(saved)) {
        if (descriptor === undefined) {
          Reflect.deleteProperty(globalThis, name);
        } else {
          Object.defineProperty(globalThis, name, descriptor);
        }
      }
    },
  };
}

function fake() {
  const asks: { path: string; fresh: boolean }[] = [];
  const reads: unknown[] = [];
  const sent: { method: string; path: string; body: string | null }[] = [];
  const answers: (Answer | undefined)[] = [];
  const stagings: { path: readonly string[]; next: unknown }[] = [];
  const reported: (Answer | undefined)[] = [];
  const told: string[] = [];
  const deps: SecretsDeps = {
    ask(path, fresh) {
      asks.push({ path, fresh });
      return Promise.resolve(reads.shift());
    },
    send(method, path, body) {
      sent.push({ method, path, body });
      return Promise.resolve(answers.shift());
    },
    report(answer) {
      reported.push(answer);
      return undefined;
    },
    stageSetting(path, change) {
      stagings.push({ path, next: change("***") });
      return Promise.resolve({ kind: "staged" });
    },
    staged: () => {
      told.push("staged");
    },
    stale: () => told.push("stale"),
  };
  return { deps, service: secretsService(deps), asks, reads, sent, answers, stagings, reported, told };
}

test("s20_23_load_asks_the_four_routes", async () => {
  const f = fake();
  f.reads.push(ENDPOINTS, HF, CONFIG, ENV);
  const read = await f.service.load();
  assert.deepEqual(
    f.asks.map((one) => one.path),
    ["/admin/endpoints", "/admin/hf/token", "/admin/config", "/admin/env"],
  );
  assert.equal(read.rows.length, 5);
  assert.equal(read.variables.length, 3);
});

const KEY = "sk-proj-THE-TYPED-KEY-1234567890";

test("s20_23_s16_27_a_connections_key_is_staged_with_only_api_key_and_a_revision_read_just_before", async () => {
  const f = fake();
  f.reads.push({ ...ENDPOINTS, revision: "r5" });
  f.answers.push(json(200, { staged: ["x"], revision: "r6" }));
  assert.deepEqual(await f.service.saveKey({ kind: "connection", id: "my groq" }, KEY, "r1"), { kind: "staged" });
  assert.deepEqual(f.asks, [{ path: "/admin/endpoints", fresh: true }], "read afresh, whatever the screen read");
  assert.deepEqual(f.sent, [{ method: "POST", path: "/admin/endpoints/my%20groq?revision=r5", body: JSON.stringify({ api_key: KEY }) }]);
  assert.deepEqual(f.told, ["staged"]);
  f.reads.push(undefined);
  assert.deepEqual(await f.service.saveKey({ kind: "connection", id: "groq" }, KEY, null), { kind: "failed" }, "no revision: nothing sent");
  assert.equal(f.sent.length, 1);
});

test("s20_23_s20_21_after_a_staging_elsewhere_the_next_connection_save_uses_the_new_revision", async () => {
  const f = fake();
  // The screen read r1; then other keys were staged, so the Gateway is at r4: no spurious 412.
  f.reads.push({ ...ENDPOINTS, revision: "r1" }, { ...ENDPOINTS, revision: "r4" });
  f.answers.push(json(200, { staged: ["x"], revision: "r2" }), json(200, { staged: ["x"], revision: "r5" }));
  assert.deepEqual(await f.service.saveKey({ kind: "connection", id: "openai" }, KEY, null), { kind: "staged" });
  await f.service.saveKey({ kind: "web_search", id: "web_search" }, KEY, null);
  assert.deepEqual(await f.service.saveKey({ kind: "connection", id: "groq" }, KEY, null), { kind: "staged" });
  assert.deepEqual(
    f.sent.map((one) => one.path),
    ["/admin/endpoints/openai?revision=r1", "/admin/endpoints/groq?revision=r4"],
  );
  f.reads.push({ ...ENDPOINTS, revision: "r5" });
  f.answers.push(json(412, { error: { message: "stale", type: "invalid_request_error", code: "config_revision_stale" } }));
  assert.deepEqual(await f.service.saveKey({ kind: "connection", id: "groq" }, KEY, null), {
    kind: "stale",
    message: "The settings changed since you opened this. Check your change and save again.",
  });
  assert.deepEqual(f.told, ["staged", "staged", "stale"]);
});

test("s20_23_s2_7_the_web_search_key_is_staged_through_put_admin_config", async () => {
  const f = fake();
  assert.deepEqual(await f.service.saveKey({ kind: "web_search", id: "web_search" }, KEY, null), { kind: "staged" });
  assert.deepEqual(f.stagings, [{ path: ["tools", "web_search", "api_key"], next: KEY }]);
});

test("s20_23_s17_8_the_hf_token_is_staged_with_the_revision_read_and_removed_by_delete", async () => {
  const f = fake();
  f.answers.push(json(200, { staged: ["gateway.toml.next"], revision: "r2" }));
  assert.deepEqual(await f.service.saveKey({ kind: "hf", id: "hf" }, KEY, "r1"), { kind: "staged" });
  assert.deepEqual(f.sent, [{ method: "PUT", path: "/admin/hf/token?revision=r1", body: JSON.stringify({ token: KEY }) }]);
  assert.deepEqual(f.told, ["staged"]);
  f.reads.push({ ...HF, revision: "r 7" });
  f.answers.push(json(200, { staged: [], revision: "r8" }));
  assert.deepEqual(await f.service.removeHfToken(null), { kind: "staged" });
  assert.deepEqual(f.asks, [{ path: "/admin/hf/token", fresh: true }], "no revision known: read afresh first");
  assert.deepEqual(f.sent[1], { method: "DELETE", path: "/admin/hf/token?revision=r%207", body: null });
  f.reads.push(undefined);
  assert.deepEqual(await f.service.removeHfToken(null), { kind: "failed" }, "no revision: nothing sent");
  assert.equal(f.sent.length, 2);
});

test("s20_23_s20_21_refusals_stale_and_no_answer", async () => {
  const f = fake();
  const refused = { error: { message: "The Hugging Face token is set by the environment variable HF_TOKEN.", type: "invalid_request_error", code: "set_by_environment" } };
  f.answers.push(json(422, refused));
  assert.deepEqual(await f.service.saveKey({ kind: "hf", id: "hf" }, KEY, "r1"), {
    kind: "refused",
    refusal: { status: 422, code: "set_by_environment", message: refused.error.message, problems: [] },
  });
  f.answers.push(json(412, { error: { message: "stale", type: "invalid_request_error", code: "config_revision_stale" } }));
  assert.deepEqual(await f.service.saveKey({ kind: "hf", id: "hf" }, KEY, "r1"), {
    kind: "stale",
    message: "The settings changed since you opened this. Check your change and save again.",
  });
  assert.deepEqual(f.told, ["stale"]);
  f.answers.push({ status: 0, body: "", contentType: null });
  assert.deepEqual(await f.service.saveKey({ kind: "hf", id: "hf" }, KEY, "r1"), { kind: "failed" });
  assert.equal(f.reported.length, 1, "shown as S-20.6 says");
});

test("s20_23_a_blank_key_or_stars_is_never_sent", async () => {
  const f = fake();
  // "***" means "keep the saved key" to the Gateway, and would be saved as a real Hugging Face token.
  for (const typed of ["  \n", "***", " *** \t"]) {
    for (const kind of ["connection", "hf", "web_search"] as const) {
      assert.deepEqual(await f.service.saveKey({ kind, id: "x" }, typed, "r1"), { kind: "empty" }, `${kind} ${JSON.stringify(typed)}`);
    }
  }
  assert.deepEqual([f.asks, f.sent, f.stagings], [[], [], []]);
});

test("s20_29_a_typed_key_goes_only_into_a_body_never_an_address_storage_a_log_or_kept_state", async () => {
  const watch = watchKeeping();
  try {
    const f = fake();
    f.answers.push(json(200, { staged: [], revision: "r2" }));
    f.answers.push(json(400, { error: { message: "malformed", type: "invalid_request_error", code: "malformed_request" } }));
    f.reads.push(ENDPOINTS);
    f.answers.push(json(200, { staged: [], revision: "r3" }));
    await f.service.saveKey({ kind: "hf", id: "hf" }, KEY, "r1");
    await f.service.saveKey({ kind: "hf", id: "hf" }, KEY, "r1");
    await f.service.saveKey({ kind: "connection", id: "groq" }, KEY, null);
    await f.service.saveKey({ kind: "web_search", id: "web_search" }, KEY, null);
    for (const one of f.sent) {
      assert.equal(one.path.includes(KEY) || one.path.includes(encodeURIComponent(KEY)), false, one.path);
    }
    assert.equal(f.sent.every((one) => one.body?.includes(KEY) === true), true, "only in the body");
    assert.deepEqual(watch.touched, []);
    assert.equal(JSON.stringify(f.reported).includes(KEY), false);
    assert.equal(JSON.stringify(f.service).includes(KEY), false, "the service keeps nothing");
  } finally {
    watch.restore();
  }
});

test("s20_29_the_service_never_names_the_browsers_storage_the_address_or_the_log", () => {
  const source = readFileSync(new URL("./secrets.ts", import.meta.url), "utf8");
  for (const word of ["localStorage", "sessionStorage", "indexedDB", "cookie", "console.", "location", "history."]) {
    assert.equal(source.includes(word), false, word);
  }
});
