// "Are you sure?" for a changing route (try-words.ts; E-2.4; the owner's
// decision 537, decisions 549 and 550; the approved sketch
// sketches/api-try-it.html): what will change in plain words, by route, red
// for routes marked x-destructive, and the exact request with the sign-in
// shown only as "(this page's sign-in, not shown)". Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type SureRoute, requestText, sureOf } from "./try-words.ts";

/** A changing route: staged unless `once`, red when `red`. */
function route(key: string, extra: Partial<SureRoute> = {}): SureRoute {
  const [method = "", path = ""] = key.split(" ");
  return {
    key,
    method,
    path,
    description: "Does a thing. More words.",
    signIn: "key",
    marks: [{ words: "Waits for Apply", code: "", kind: "staged" }],
    tryIt: { offered: true, kind: "ask" },
    ...extra,
  };
}

const LATER = " It takes effect only when you press Apply; until then it waits in the orange bar, and you can throw it away there.";

test("e2_4_try_it_are_you_sure_says_what_will_change", () => {
  const patch = route("PATCH /admin/settings/{section}");
  const sent = { address: "/admin/settings/server?revision=3f2a", headers: {}, body: '{\n  "log_level": "debug",\n  "max_request_mb": null,\n  "api_key": "***"\n}' };
  const sure = sureOf(patch, sent, { "path:section": "server" }, false);
  assert.equal(
    sure.words,
    `This stages a change to your [server] settings: log_level becomes "debug"; max_request_mb goes back to its default; api_key keeps its current key.${LATER}`,
  );
  assert.equal(sure.red, false);
  assert.equal(sure.yes, "Yes, send it");
  assert.equal(
    sure.request,
    'PATCH /admin/settings/server?revision=3f2a\nContent-Type: application/json\nCookie: (this page\'s sign-in, not shown)\n\n{\n  "log_level": "debug",\n  "max_request_mb": null,\n  "api_key": "***"\n}',
  );
  // On /docs (no orange bar, decision 549).
  assert.equal(sureOf(patch, sent, { "path:section": "server" }, true).words.endsWith(" It takes effect only when you press Apply on the Settings page."), true);
  // Replacing a section, removing a connection.
  assert.equal(
    sureOf(route("PUT /admin/settings/{section}"), { ...sent, body: "{}" }, { "path:section": "hf" }, false).words,
    `This stages a new [hf] section of your settings, replacing the whole section: any setting you leave out goes back to its default.${LATER}`,
  );
  assert.equal(
    sureOf(route("DELETE /admin/endpoints/{id}"), { address: "/admin/endpoints/openai", headers: {}, body: null }, { "path:id": "openai" }, false).words,
    `This stages removing the connection "openai": its saved key, the online models only it serves, and the aliases that name them.${LATER}`,
  );
  // Apply: red, "Yes, apply now".
  const apply = sureOf(
    route("POST /admin/config-apply", { tryIt: { offered: true, kind: "red" }, marks: [{ words: "Changes at once", code: "", kind: "once" }] }),
    { address: "/admin/config-apply?revision=3f2a", headers: { "If-Match": '"3f2a"' }, body: null },
    {},
    false,
  );
  assert.equal(apply.words, "This applies every waiting change now. It cannot be undone from here: changes take effect straight away, a model may be restarted and chats in progress may be cut off.");
  assert.equal(apply.red, true);
  assert.equal(apply.yes, "Yes, apply now");
  assert.equal(apply.request, "POST /admin/config-apply?revision=3f2a\nIf-Match: \"3f2a\"\nCookie: (this page's sign-in, not shown)");
  // Loading a model.
  const load = sureOf(
    route("POST /admin/load-model", { marks: [{ words: "Changes at once", code: "", kind: "once" }] }),
    { address: "/admin/load-model", headers: {}, body: '{"model":"Qwen/Qwen3-8B-GGUF:Q4_K_M"}' },
    {},
    false,
  );
  assert.equal(load.words, "This loads Qwen/Qwen3-8B-GGUF:Q4_K_M now. Other models may be unloaded to make room, and its files may be downloaded first; it can take minutes.");
  // Other routes: the first sentence of their own description, then when it takes effect.
  assert.equal(sureOf(route("DELETE /admin/aliases/{name}"), { address: "/admin/aliases/chat", headers: {}, body: null }, {}, false).words, `Does a thing.${LATER}`);
  const red = route("POST /admin/caches/clear", { tryIt: { offered: true, kind: "red" }, marks: [{ words: "", code: "", kind: "once" }, { words: "", code: "", kind: "danger" }] });
  const clear = sureOf(red, { address: "/admin/caches/clear", headers: {}, body: "{}" }, {}, false);
  assert.equal(clear.words, "Does a thing. This happens straight away.");
  assert.equal(clear.red, true);
  assert.equal(clear.yes, "Yes, send it");
  assert.equal(sureOf(route("POST /admin/x", { description: "—" }), { address: "/admin/x", headers: {}, body: null }, {}, false).words, `This stages a change.${LATER}`);
  // A route open to everyone: no Cookie line.
  assert.equal(requestText("POST", { address: "/x", headers: {}, body: null }, "open"), "POST /x");
});

test("e2_4_try_it_posts_that_change_no_settings_get_the_lighter_warning", () => {
  // Milestone 17.3 (the owner's decision 537, rule 6): no red, it changes no settings, and what it still does.
  const light = (key: string, description = "Does a thing. More words.") =>
    route(key, { description, marks: [], tryIt: { offered: true, kind: "light" } });
  const chatBody = '{\n  "model": "Qwen3-8B-Q4_K_M",\n  "messages": [],\n  "stream": false\n}';
  const chat = sureOf(light("POST /v1/chat/completions"), { address: "/v1/chat/completions", headers: {}, body: chatBody }, {}, false);
  assert.equal(chat.words, "This changes no settings, but it runs the model Qwen3-8B-Q4_K_M to write a reply. For an online model, the provider may charge for it.");
  assert.equal(chat.red, false);
  assert.equal(chat.yes, "Yes, send it");
  assert.equal(chat.request, `POST /v1/chat/completions\nContent-Type: application/json\nCookie: (this page's sign-in, not shown)\n\n${chatBody}`);
  const words = (key: string, body: string | null = "{}") => sureOf(light(key), { address: key.split(" ")[1] ?? "", headers: {}, body }, {}, false).words;
  assert.equal(words("POST /v1/chat/completions", "{}"), "This changes no settings, but it runs the model named in the body to write a reply. For an online model, the provider may charge for it.");
  // Old-style completions, Responses (19.12) and Anthropic Messages (19.13) run a model as a chat does.
  for (const key of ["POST /v1/completions", "POST /v1/responses", "POST /v1/messages"]) {
    assert.equal(
      words(key, '{"model": "tiny", "input": "Hi"}'),
      "This changes no settings, but it runs the model tiny to write a reply. For an online model, the provider may charge for it.",
    );
  }
  assert.equal(words("POST /v1/tools/web_search"), "This changes no settings, but it sends your search to Brave Search. Brave may charge for it.");
  assert.equal(
    words("POST /admin/hf/token/validate", null),
    "This changes no settings, but it asks Hugging Face whether it accepts the Gateway's saved token. The token is never shown here.",
  );
  assert.equal(words("POST /admin/library/remove-preview"), "This changes no settings and deletes nothing: it only says how much space removing these files would free.");
  assert.equal(words("POST /admin/reveal"), "This changes no settings, but it opens a File Explorer window on this computer at the model's files.");
  // Another such route: its own first sentence; the same on /docs (nothing waits for Apply).
  assert.equal(words("POST /admin/other"), "This changes no settings. Does a thing.");
  assert.equal(sureOf(light("POST /admin/other", "—"), { address: "/admin/other", headers: {}, body: null }, {}, true).words, "This changes no settings.");
});
