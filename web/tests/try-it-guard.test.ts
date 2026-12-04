// The guard for Try it (src/services/try-it.ts, E-2.4; PLAN-TRY-IT.md,
// "Which routes get Try it: the rule"): every route of the committed
// docs/openapi.json, read as the API screen reads it, has its verdict
// written out here, so a route added or removed, or one whose verdict
// changes, fails until someone writes its verdict down, and a new route
// that takes a key or never ends cannot get a button silently. Node's own
// test runner.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { readApiDoc } from "../src/services/api-docs.ts";
import { NO_TRY, type Verdict } from "../src/services/try-it.ts";

/** A verdict in short: its kind, or the name of its reason in NO_TRY. */
function short(verdict: Verdict): string {
  if (verdict.offered) {
    return verdict.kind;
  }
  return Object.entries(NO_TRY).find(([, words]) => words === verdict.reason)?.[0] ?? `unknown reason: ${verdict.reason}`;
}

/** Every route of the committed description and its verdict, written out (126 routes). */
const VERDICTS: Readonly<Record<string, string>> = {
  "GET /admin/aliases": "reading",
  // Its answer holds a new key, shown only once (S-3.16; PLAN-27.md, 18.2).
  "POST /admin/api-keys": "newKey",
  "GET /admin/api-keys": "reading",
  "DELETE /admin/api-keys/{id}": "red",
  "POST /admin/aliases": "ask",
  "GET /admin/aliases/{name}": "reading",
  "PUT /admin/aliases/{name}": "ask",
  "PATCH /admin/aliases/{name}": "ask",
  "DELETE /admin/aliases/{name}": "ask",
  "GET /admin/caches": "reading",
  "POST /admin/caches/clear": "red",
  "GET /admin/caches/{key}": "reading",
  "GET /admin/cloud-models": "reading",
  "POST /admin/cloud-models/refresh": "ask",
  "GET /admin/config": "reading",
  "PUT /admin/config": "ask",
  "POST /admin/config-apply": "red",
  "GET /admin/config-dirty": "reading",
  "GET /admin/config-log": "reading",
  "GET /admin/config-pending": "reading",
  "POST /admin/config-revert": "red",
  "GET /admin/downloads": "reading",
  "POST /admin/downloads": "ask",
  "DELETE /admin/downloads/{id}": "red",
  "GET /admin/endpoints": "reading",
  "GET /admin/endpoints/{id}": "reading",
  "POST /admin/endpoints/{id}": "key",
  // A merge patch: api_key (writeOnly) is not required (17.2); a typed key is refused before sending.
  "PATCH /admin/endpoints/{id}": "ask",
  "DELETE /admin/endpoints/{id}": "ask",
  "GET /admin/env": "reading",
  "GET /admin/folders": "reading",
  "GET /admin/folders/suggested": "reading",
  "GET /admin/hf/model/{owner}/{name}": "reading",
  "GET /admin/hf/model/{owner}/{name}/readme": "reading",
  "GET /admin/hf/model/{owner}/{name}/versions": "reading",
  "GET /admin/hf/relay/{tag}/{path}": "file",
  // It reaches Hugging Face, maybe with the saved token, as the GET does (decision of 17.1's review).
  "HEAD /admin/hf/relay/{tag}/{path}": "file",
  "GET /admin/hf/search": "reading",
  // It needs no key and changes nothing (S-3.17).
  "POST /admin/identity": "light",
  "GET /admin/hf/token": "reading",
  "PUT /admin/hf/token": "key",
  "DELETE /admin/hf/token": "ask",
  "POST /admin/hf/token/validate": "light",
  "GET /admin/library": "reading",
  "POST /admin/library/remove": "red",
  "POST /admin/library/remove-preview": "light",
  "GET /admin/llama/backend": "reading",
  "POST /admin/llama/backend": "red",
  "POST /admin/llama/install": "red",
  "GET /admin/llama/options": "reading",
  "GET /admin/llama/release-notes": "reading",
  "GET /admin/llama/update": "reading",
  "POST /admin/llama/update": "red",
  "POST /admin/load-model": "ask",
  "GET /admin/load-progress": "reading",
  "GET /admin/local-models": "reading",
  "POST /admin/local-models": "ask",
  "PUT /admin/local-models": "ask",
  "PATCH /admin/local-models": "ask",
  "DELETE /admin/local-models": "ask",
  "GET /admin/logs": "reading",
  // A ZIP file to save (17.4); following a log is reading it again, so it has no route of its own.
  "GET /admin/logs/export": "file",
  "GET /admin/logs/sources": "reading",
  "GET /admin/model-chat-template": "reading",
  "GET /admin/model-info": "reading",
  "GET /admin/model-path": "reading",
  "GET /admin/models": "reading",
  "POST /admin/models": "ask",
  "PUT /admin/models": "ask",
  "PATCH /admin/models": "ask",
  "DELETE /admin/models": "ask",
  "GET /admin/orphans": "reading",
  "GET /admin/profiles": "reading",
  "POST /admin/profiles": "ask",
  "GET /admin/profiles/{name}": "reading",
  "PUT /admin/profiles/{name}": "ask",
  "PATCH /admin/profiles/{name}": "ask",
  "DELETE /admin/profiles/{name}": "ask",
  "GET /admin/progress": "endless",
  // The command queue's cancels (24.19): each stops a running command for good, so each asks first (red).
  "POST /admin/queue/cancel": "red",
  "POST /admin/queue/cancel-pending": "red",
  // The request monitor (17.5): reading it is reading; clearing drops the finished chats for good, so it asks first (red).
  "GET /admin/requests": "reading",
  "DELETE /admin/requests": "red",
  "GET /admin/requests/{id}": "reading",
  "POST /admin/reveal": "light",
  "GET /admin/schema": "reading",
  "GET /admin/secrets": "reading",
  "PUT /admin/secrets/{name}": "key",
  "DELETE /admin/secrets/{name}": "ask",
  "GET /admin/settings/{section}": "reading",
  "PUT /admin/settings/{section}": "ask",
  "PATCH /admin/settings/{section}": "ask",
  "GET /admin/status": "reading",
  "GET /admin/stt-models": "reading",
  "POST /admin/stt-models": "ask",
  "PUT /admin/stt-models": "ask",
  "PATCH /admin/stt-models": "ask",
  "DELETE /admin/stt-models": "ask",
  "POST /admin/switch-profile": "ask",
  "GET /admin/system": "reading",
  "POST /admin/unload-model": "red",
  // The embedding helper (milestone 24.10): the state and the plan of a choice are reads; the unload stops the helper.
  "GET /admin/embedding-model": "reading",
  "GET /admin/embedding-model/resolve": "reading",
  "POST /admin/embedding-model/unload": "red",
  "POST /admin/validate-chat-template": "light",
  "POST /admin/validate-model": "light",
  "GET /auth": "key",
  "GET /config": "reading",
  "GET /config/": "reading",
  "GET /config/{rest}": "file",
  "POST /detokenize": "light",
  "GET /docs": "reading",
  "GET /health": "reading",
  "GET /metrics": "reading",
  "GET /metrics/": "reading",
  // llama-server's router routes (milestone 19.11): the list is a read; loading and unloading are the load routes' own.
  "GET /models": "reading",
  "GET /models/": "reading",
  "POST /models/load": "ask",
  "POST /models/unload": "red",
  "GET /openapi.json": "reading",
  // The model server's own routes and the token count (milestone 19.10): reads that change nothing.
  "GET /props": "reading",
  "GET /props/": "reading",
  "POST /shutdown": "stops",
  "GET /slots": "reading",
  "GET /slots/": "reading",
  "POST /tokenize": "light",
  "POST /v1/chat/completions": "light",
  "POST /v1/chat/completions/count_tokens": "light",
  "POST /v1/completions": "light",
  // Embeddings (milestone 24.9): change no settings; a model named loads on request.
  "POST /v1/embeddings": "light",
  "POST /v1/rerank": "light",
  // Anthropic Messages and their count (milestone 19.13): they change no settings.
  "POST /v1/messages": "light",
  "POST /v1/messages/count_tokens": "light",
  "POST /v1/responses": "light",
  "GET /v1/models": "reading",
  "GET /v1/models/": "reading",
  "GET /v1/models/{id}": "reading",
  "POST /v1/tools/web_search": "light",
  // The live connection (milestone 20.1): a plain read answers its bare 400 or 503; it changes nothing.
  "GET /v1/realtime": "reading",
};

test("e2_4_try_it_every_route_of_the_committed_description_has_its_verdict", () => {
  const committed: unknown = JSON.parse(readFileSync(new URL("../../docs/openapi.json", import.meta.url), "utf8"));
  const doc = readApiDoc(committed);
  assert.ok(doc !== undefined);
  const found = Object.fromEntries(doc.groups.flatMap((group) => group.routes).map((route) => [route.key, short(route.tryIt)]));
  assert.equal(Object.keys(VERDICTS).length, 139);
  assert.deepEqual(found, VERDICTS, "a route added, removed or changed needs its verdict written here");
});

test("s3_16_e2_4_creating_a_named_key_has_no_try_it", () => {
  assert.equal(NO_TRY.newKey, "No Try it here: its answer holds a new key, and keys are never shown on this page.");
});
