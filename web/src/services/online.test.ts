// The online models in effect (online.ts, S-20.14): `GET /admin/config`'s
// `[[model]]` entries with their connection's key status and hint from
// `GET /admin/endpoints`, read field by field, asked every 5 seconds only
// while watched (decision 454). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  LIST_EVERY_MS,
  type OnlineDeps,
  type OnlineRow,
  endpointLabel,
  needsKey,
  onlineStore,
  readOnlineModels,
  withKeys,
} from "./online.ts";

const CONFIG = {
  revision: "r1",
  settings: {},
  config: {
    endpoint: [{ id: "groq", api_key: "***" }],
    model: [
      {
        name: "groq/llama-4",
        kind: "chat",
        description: "Llama 4",
        context: 131072,
        thinking: "never",
        upstream: "llama-4",
        endpoints: ["groq"],
        images: true,
      },
      { name: "openai/whisper-1", kind: "transcription", upstream: "whisper-1", endpoints: ["openai", "groq"] },
      { name: "lonely" },
      { name: "" },
      null,
      { name: 3 },
    ],
  },
};

const ENDPOINTS = {
  revision: "r1",
  supported: {},
  endpoints: [
    { id: "groq", protocol: "openai", base_url: "x", status: "set", hint: "gsk_…1234", models: [] },
    { id: "openai", protocol: "openai", base_url: "y", status: "reenter", hint: null, models: [] },
  ],
};

const LLAMA: OnlineRow = {
  name: "groq/llama-4",
  kind: "chat",
  context: 131072,
  images: true,
  upstream: "llama-4",
  endpoint: "groq",
  endpoints: ["groq"],
  keyStatus: "set",
  hint: "gsk_…1234",
};

test("s20_14_s16_2_the_online_models_are_read_from_the_config_field_by_field", () => {
  assert.deepEqual(readOnlineModels(CONFIG), [
    { name: "groq/llama-4", kind: "chat", context: 131072, images: true, upstream: "llama-4", endpoint: "groq", endpoints: ["groq"] },
    // Every connection it comes through, in order (S-20.14, S-20.26); `endpoint` is the first.
    { name: "openai/whisper-1", kind: "transcription", context: null, images: false, upstream: "whisper-1", endpoint: "openai", endpoints: ["openai", "groq"] },
    { name: "lonely", kind: "chat", context: null, images: false, upstream: "", endpoint: null, endpoints: [] },
  ]);
  assert.deepEqual(readOnlineModels({ config: {} }), []);
  assert.deepEqual(readOnlineModels({ config: { model: "x" } }), []);
  for (const bad of [undefined, null, 3, [], {}, { config: [] }]) {
    assert.equal(readOnlineModels(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_14_s16_26_each_model_has_its_connections_key_status_and_hint", () => {
  const models = readOnlineModels(CONFIG) ?? [];
  const rows = withKeys(models, [
    { id: "groq", status: "set", hint: "gsk_…1234" },
    { id: "openai", status: "reenter", hint: null },
  ]);
  assert.deepEqual(rows[0], LLAMA);
  assert.equal(rows[1]?.keyStatus, "reenter");
  assert.equal(rows[2]?.keyStatus, null, "no connection in effect");
  assert.equal(endpointLabel(LLAMA), "groq · key set");
  assert.equal(endpointLabel({ ...LLAMA, keyStatus: "missing" }), "groq");
  assert.equal(endpointLabel({ ...LLAMA, endpoint: null, keyStatus: null }), "");
  assert.equal(needsKey(LLAMA), false);
  assert.equal(needsKey({ ...LLAMA, keyStatus: "missing" }), true);
  assert.equal(needsKey({ ...LLAMA, keyStatus: "reenter" }), true);
  assert.equal(needsKey({ ...LLAMA, keyStatus: null }), false);
});

test("s20_14_s20_5_the_online_models_are_asked_every_5_seconds_only_while_watched", async () => {
  const timers = new Map<number, () => Promise<void>>();
  let next = 0;
  const configs: unknown[] = [CONFIG, { odd: true }];
  const lists: unknown[] = [ENDPOINTS, ENDPOINTS];
  const asked: string[] = [];
  let unreadable = 0;
  const deps: OnlineDeps = {
    askConfig(fresh) {
      asked.push(`config ${fresh}`);
      return Promise.resolve(configs.shift());
    },
    askEndpoints(fresh) {
      asked.push(`endpoints ${fresh}`);
      return Promise.resolve(lists.shift());
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, LIST_EVERY_MS);
      next += 1;
      const id = next;
      timers.set(id, task);
      void task();
      return () => timers.delete(id);
    },
    unreadable: () => {
      unreadable += 1;
    },
  };
  const store = onlineStore(deps);
  assert.equal(timers.size, 0);
  const stop = store.watch(() => undefined);
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve();
  }
  assert.equal(store.now().known, true);
  assert.deepEqual(store.now().rows[0], LLAMA);
  for (const task of timers.values()) {
    await task();
  }
  assert.equal(unreadable, 1);
  assert.equal(store.now().rows.length, 3, "the list stays");
  configs.push(CONFIG);
  lists.push(undefined);
  await store.refresh();
  assert.equal(store.now().rows[0]?.keyStatus, "set", "no connections answer keeps the last ones");
  assert.deepEqual(asked, ["config false", "endpoints false", "config false", "endpoints false", "config true", "endpoints true"]);
  stop();
  assert.equal(timers.size, 0);
});
