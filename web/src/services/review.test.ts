// The review of the changes waiting to be applied (review.ts, S-20.21,
// S-2.8, E-1.3): `GET /admin/config-pending` read field by field, each
// change with its value now, after and when it takes effect, a key only as
// "(new key)", "(removed)" or "(unchanged)". Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { RESTART_LINE, RESTART_NOTICE, readReview, valueText, whenWord } from "./review.ts";

/** The Gateway's example answer (crates/gateway/src/settings/examples). */
const PENDING = {
  pending: true,
  config: { local: { max_loaded_models: 2 }, endpoint: [{ id: "openai", api_key: "***" }] },
  changes: [
    { path: "local.max_loaded_models", running: 1, pending: 2, applies: "next_load", staged_by: null, restart_required: false, needs_secret: false },
    { path: "endpoint.openai.api_key", running: "***", pending: "***", applies: "apply", secret: true, staged_by: null, restart_required: false, needs_secret: false },
    { path: "endpoint.groq.api_key", running: null, pending: "***", applies: "apply", secret: true },
    { path: "hf.token", running: "***", pending: null, applies: "next_download", secret: true },
    { path: "endpoint.groq", running: null, pending: { id: "groq", api_key: "***" }, applies: "apply" },
    { path: "stt.model", running: "a", pending: "b", applies: "next_start", restart_required: true },
  ],
  restart_required: true,
  profile: { active_profile: "default" },
  file_changed_since_staged: false,
  revision: "3f2a",
};

test("s20_21_s2_8_the_review_lists_each_change_now_after_and_when", () => {
  assert.deepEqual(readReview(PENDING), {
    pending: true,
    revision: "3f2a",
    restartRequired: true,
    fileChanged: false,
    config: PENDING.config,
    rows: [
      { path: "local.max_loaded_models", now: "1", after: "2", when: "next load", secret: false, restart: false },
      { path: "endpoint.openai.api_key", now: "(unchanged)", after: "(new key)", when: "at once", secret: true, restart: false },
      { path: "endpoint.groq.api_key", now: "—", after: "(new key)", when: "at once", secret: true, restart: false },
      { path: "hf.token", now: "(unchanged)", after: "(removed)", when: "next download", secret: true, restart: false },
      { path: "endpoint.groq", now: "—", after: '{"id":"groq","api_key":"***"}', when: "at once", secret: false, restart: false },
      { path: "stt.model", now: "a", after: "b", when: "next start", secret: false, restart: true },
    ],
  });
  assert.equal(RESTART_LINE, "Some of these take effect when the Gateway restarts.");
  assert.equal(RESTART_NOTICE, "Restart the Gateway for these changes: Quit it from the tray and start it again.");
});

test("s20_21_e1_3_the_review_says_when_gateway_toml_was_changed_by_hand", () => {
  assert.equal(readReview({ ...PENDING, file_changed_since_staged: true })?.fileChanged, true);
});

test("s20_21_s2_8_a_bad_field_never_breaks_the_review", () => {
  for (const bad of [undefined, null, 3, [], {}, { changes: {} }]) {
    assert.equal(readReview(bad), undefined, JSON.stringify(bad));
  }
  assert.deepEqual(
    readReview({
      pending: "yes",
      config: [],
      changes: [null, { path: 3 }, { path: "x", applies: "someday", secret: "true", running: true, pending: false }],
      restart_required: 1,
      revision: 7,
    }),
    {
      pending: false,
      revision: null,
      restartRequired: false,
      fileChanged: false,
      config: null,
      rows: [{ path: "x", now: "true", after: "false", when: "someday", secret: false, restart: false }],
    },
  );
});

test("s20_21_when_and_values_in_words", () => {
  assert.equal(whenWord("apply"), "at once");
  assert.equal(whenWord("next_request"), "next request");
  assert.equal(whenWord("next_load"), "next load");
  assert.equal(whenWord("next_download"), "next download");
  assert.equal(whenWord("next_start"), "next start");
  assert.equal(valueText(null), "—");
  assert.equal(valueText("text"), "text");
  assert.equal(valueText(""), '""');
  assert.equal(valueText(3), "3");
  assert.equal(valueText([1, "a"]), '[1,"a"]');
});
