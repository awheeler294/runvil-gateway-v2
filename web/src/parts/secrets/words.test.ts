// The Secrets section's words (words.ts, S-20.23), as the owner's approved
// sketch (sketches/settings-secrets-security.html) has them. Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { HF_BY_ENVIRONMENT, type SecretRow, boxLabel, chip, markLetters, offer, rowName, subline } from "./words.ts";

function row(more: Partial<SecretRow>): SecretRow {
  return {
    kind: "connection",
    id: "openai",
    status: "set",
    hint: "sk-…a1b2",
    models: [],
    variable: null,
    byEnvironment: false,
    savedKept: false,
    offer: "replace",
    ...more,
  };
}

test("s20_23_each_row_s_name_mark_and_line_under_it", () => {
  assert.equal(rowName(row({})), "openai");
  assert.equal(rowName(row({ kind: "hf", id: "hf" })), "Hugging Face token");
  assert.equal(rowName(row({ kind: "web_search", id: "web_search" })), "Web search key");
  assert.equal(markLetters(row({ id: "my-groq" })), "MY");
  assert.equal(markLetters(row({ kind: "hf", id: "hf" })), "HF");
  assert.equal(markLetters(row({ kind: "web_search", id: "web_search" })), "WS");
  assert.deepEqual(subline(row({})), { text: "sk-…a1b2", mono: true });
  assert.deepEqual(subline(row({ hint: null, models: ["a", "b"] })), { text: "Serves a, b", mono: false });
  assert.deepEqual(subline(row({ hint: null })), { text: "Serves nothing yet", mono: false });
});

test("s20_23_the_chips", () => {
  assert.equal(chip(row({}), false).text, "Key set");
  assert.equal(chip(row({ status: "missing" }), false).text, "No key");
  assert.equal(chip(row({ status: "reenter" }), false).text, "Enter again");
  assert.deepEqual(chip(row({}), true), { text: "Waiting for Apply", tone: "staged" });
});

test("s20_23_what_each_row_offers", () => {
  assert.deepEqual(offer(row({})), { kind: "buttons", label: "Replace", remove: false });
  assert.deepEqual(offer(row({ status: "missing", offer: "add", hint: null })), { kind: "buttons", label: "＋ Add key", remove: false });
  // A saved Hugging Face token can be removed.
  assert.deepEqual(offer(row({ kind: "hf", id: "hf" })), { kind: "buttons", label: "Replace", remove: true });
  // HF_TOKEN decides: no box.
  assert.deepEqual(offer(row({ kind: "hf", id: "hf", byEnvironment: true, offer: null })), { kind: "note", text: HF_BY_ENVIRONMENT });
  assert.equal(HF_BY_ENVIRONMENT, "Set by the environment variable HF_TOKEN");
  // `${NAME}` in gateway.toml.
  assert.deepEqual(offer(row({ kind: "web_search", id: "web_search", variable: "BRAVE_API_KEY" })), {
    kind: "note",
    text: "From the environment variable BRAVE_API_KEY",
  });
  assert.equal(boxLabel(row({})), "Replacement key for openai");
  assert.equal(boxLabel(row({ status: "missing" })), "New key for openai");
});
