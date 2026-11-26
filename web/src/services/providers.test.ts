// The providers list's plain rules (providers.ts, S-20.19, S-20.20,
// S-16.32): which providers are offered (decision 451), newest first,
// families, snapshot groups, "✓ Added" and "✓ Key set" as in effect,
// what "connected" means (decision 452) and the connect's body. Node's own
// test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  EMPTY_KEY,
  HIDE_ANTHROPIC,
  KEY_NOTE,
  OFFER_GEMINI,
  type Model,
  type Provider,
  canRemove,
  connectStep,
  familiesOf,
  groupSnapshots,
  isAdded,
  isConnected,
  keyLabel,
  keyPlaceholder,
  keySet,
  kindsOf,
  newestFirst,
  noOpenAiAddress,
  offerOf,
  removeQuestion,
  stagedEndpointIds,
  visibleModels,
} from "./providers.ts";

function model(id: string, extra: Partial<Model> = {}): Model {
  return {
    id,
    displayName: id,
    family: null,
    variantOf: null,
    variant: null,
    kind: "chat",
    context: 128_000,
    releasedAt: null,
    images: false,
    pdf: false,
    audio: false,
    tools: false,
    thinking: false,
    ...extra,
  };
}

function provider(name: string, extra: Partial<Provider> = {}): Provider {
  return {
    name,
    displayName: name,
    tier: "prime",
    status: "ok",
    openaiBaseUrl: `https://api.${name}.example/v1`,
    models: [],
    ...extra,
  };
}

const SUPPORTED = { anthropic: "anthropic", gemini: "openai", groq: "openai", openai: "openai" };

test("s20_19_s16_25_providers_offered_until_the_anthropic_part", () => {
  assert.equal(HIDE_ANTHROPIC, true, "the owner's answer to question 2 (decision 477)");
  assert.equal(OFFER_GEMINI, true, "the owner's answer to question 3 (decision 477)");
  assert.equal(offerOf(provider("groq"), SUPPORTED), "offered");
  assert.equal(offerOf(provider("openai"), SUPPORTED), "offered");
  assert.equal(offerOf(provider("examplelabs", { openaiBaseUrl: null }), SUPPORTED), "offered", "listed, refused when added");
  assert.equal(offerOf(provider("anthropic"), SUPPORTED), "hidden");
  assert.equal(offerOf(provider("anthropic"), {}), "hidden", "known by name before the endpoints are read");
  assert.equal(offerOf(provider("anthropic"), SUPPORTED, { hideAnthropic: false, offerGemini: true }), "greyed");
  assert.equal(offerOf(provider("gemini"), SUPPORTED), "offered");
  const google = provider("google", { openaiBaseUrl: "https://generativelanguage.googleapis.com/v1beta/openai/" });
  assert.equal(offerOf(google, {}), "offered");
  assert.equal(offerOf(google, {}, { hideAnthropic: true, offerGemini: false }), "hidden");
  assert.equal(offerOf(provider("gemini"), SUPPORTED, { hideAnthropic: true, offerGemini: false }), "hidden");
  assert.equal(offerOf(provider("other"), { other: "gemini" }), "hidden", "any provider whose built-in format isn't OpenAI's");
});

test("s20_19_models_newest_first_with_undated_ones_last_in_sheet_order", () => {
  const models = [
    model("a"),
    model("b", { releasedAt: "2025-01-02" }),
    model("c", { releasedAt: "2026-03-01" }),
    model("d"),
    model("e", { releasedAt: "2025-01-02" }),
    model("f", { releasedAt: "not a date" }),
  ];
  assert.deepEqual(
    newestFirst(models).map((one) => one.id),
    ["c", "b", "e", "a", "d", "f"],
  );
});

test("s20_19_the_type_and_family_boxes_and_what_they_show", () => {
  const models = [
    model("e1", { kind: "embedding", family: "text-embedding" }),
    model("g1", { family: "gpt-4o" }),
    model("w1", { kind: "transcription", family: "whisper" }),
    model("g2", { family: "GPT-5" }),
    model("o1", { family: null }),
    model("g3", { family: "gpt-4o" }),
  ];
  assert.deepEqual(kindsOf(models), ["chat", "transcription", "embedding"], "Chat first, then the chips' order");
  assert.deepEqual(kindsOf([model("e", { kind: "embedding" }), model("x", { kind: "odd" })]), ["embedding", "odd"]);
  assert.deepEqual(familiesOf(models), ["gpt-4o", "GPT-5", "text-embedding", "whisper"]);
  assert.deepEqual(
    visibleModels(models, "chat", null).map((one) => one.id),
    ["g1", "g2", "o1", "g3"],
  );
  assert.deepEqual(
    visibleModels(models, "chat", "gpt-4o").map((one) => one.id),
    ["g1", "g3"],
  );
  assert.deepEqual(
    visibleModels(models, null, "whisper").map((one) => one.id),
    ["w1"],
  );
});

test("s20_19_a_snapshot_is_grouped_under_the_model_it_is_a_version_of", () => {
  const models = [
    model("gpt-4o", { releasedAt: "2024-05-13" }),
    model("gpt-4o-2024-08-06", { variantOf: "gpt-4o", variant: "2024-08-06", releasedAt: "2024-08-06" }),
    model("gpt-4o-2024-05-13", { variantOf: "gpt-4o", variant: null, displayName: "GPT-4o May", releasedAt: "2024-05-13" }),
    model("deep", { variantOf: "gpt-4o-2024-08-06", variant: "deep" }),
    model("orphan", { variantOf: "gone", releasedAt: "2026-01-01" }),
    model("self", { variantOf: "self" }),
    model("loop-a", { variantOf: "loop-b" }),
    model("loop-b", { variantOf: "loop-a" }),
  ];
  const groups = groupSnapshots(models);
  assert.deepEqual(
    groups.map((group) => [group.model.id, group.snapshots.map((one) => [one.id, one.label])]),
    [
      ["orphan", []],
      [
        "gpt-4o",
        [
          ["gpt-4o-2024-08-06", "2024-08-06"],
          ["gpt-4o-2024-05-13", "GPT-4o May"],
          ["deep", "deep"],
        ],
      ],
      ["self", []],
      ["loop-a", []],
      ["loop-b", []],
    ],
  );
});

const GROQ_IN_EFFECT = {
  id: "groq",
  status: "set" as const,
  models: [{ name: "groq/llama-4", upstream: "llama-4" }],
};

test("s20_19_s20_20_added_and_key_set_follow_what_is_in_effect", () => {
  const effect = [GROQ_IN_EFFECT, { id: "mistral", status: "missing" as const, models: [] }];
  assert.equal(isAdded("groq", "llama-4", effect), true);
  assert.equal(isAdded("groq", "llama-5", effect), false);
  assert.equal(isAdded("openai", "llama-4", effect), false);
  assert.equal(keySet("groq", effect), true);
  assert.equal(keySet("mistral", effect), false);
  assert.equal(keySet("openai", effect), false);
});

test("s20_20_connected_means_in_effect_or_in_the_staged_edit", () => {
  const effect = [GROQ_IN_EFFECT];
  const staged = { endpoint: [{ id: "mistral" }, { id: 4 }, null, { id: "openai", base_url: "x" }] };
  assert.deepEqual(stagedEndpointIds(staged), ["mistral", "openai"]);
  assert.equal(stagedEndpointIds(null), null);
  assert.deepEqual(stagedEndpointIds({}), []);
  assert.deepEqual(stagedEndpointIds({ endpoint: "x" }), []);
  assert.equal(isConnected("groq", effect, null), true, "nothing staged: what is in effect");
  assert.equal(isConnected("mistral", effect, null), false);
  assert.equal(isConnected("mistral", effect, ["mistral", "groq"]), true, "a connection already staged");
  assert.equal(isConnected("groq", effect, ["mistral"]), false, "a staged removal: the next Add asks for the key");
});

test("s20_20_s16_32_the_connects_body", () => {
  const groq = provider("groq", {
    displayName: "Groq",
    openaiBaseUrl: "https://api.groq.com/openai/v1",
    models: [model("llama-4"), model("qwen-3"), model("whisper")],
  });
  assert.deepEqual(connectStep(groq, [], false, null), { kind: "nothing" });
  assert.deepEqual(connectStep(groq, ["llama-4"], false, null), { kind: "ask-key" }, "the key box opens");
  assert.deepEqual(connectStep(groq, ["llama-4"], false, "   "), { kind: "refused", message: EMPTY_KEY });
  assert.equal(EMPTY_KEY, "Enter a key to connect.");
  assert.deepEqual(connectStep(groq, ["llama-4", "nope", "qwen-3", "llama-4"], false, " gsk_1 "), {
    kind: "send",
    id: "groq",
    body: { base_url: "https://api.groq.com/openai/v1", api_key: " gsk_1 ", models: ["llama-4", "qwen-3"] },
  });
  assert.deepEqual(
    connectStep(groq, ["whisper"], true, null),
    { kind: "send", id: "groq", body: { models: ["whisper"] } },
    "a provider already connected gets only the models",
  );
  const none = provider("examplelabs", { displayName: "Example Labs", openaiBaseUrl: null, models: [model("x")] });
  assert.deepEqual(connectStep(none, ["x"], false, null), {
    kind: "refused",
    message: "Example Labs has no OpenAI-compatible endpoint",
  });
  assert.equal(noOpenAiAddress(none), "Example Labs has no OpenAI-compatible endpoint");
  assert.equal(noOpenAiAddress(groq), null);
});

test("s20_20_s20_29_the_key_boxs_words", () => {
  assert.equal(keyLabel("Groq"), "Groq API key");
  assert.equal(keyPlaceholder("Groq"), "Paste your Groq API key");
  assert.equal(KEY_NOTE, "The key is kept by the Gateway, encrypted, and never shown again.");
});

test("s20_20_s16_28_remove_asks_first_in_the_pages_own_words", () => {
  assert.equal(removeQuestion("Groq", 2), "Remove Groq? Its key and its 2 models are removed when you apply the changes.");
  assert.equal(removeQuestion("openai", 1), "Remove openai? Its key and its 1 model are removed when you apply the changes.");
  assert.equal(removeQuestion("x", 0), "Remove x? Its key and its 0 models are removed when you apply the changes.");
});

test("s20_20_s16_28_remove_is_offered_for_a_connection_in_effect_not_already_being_removed", () => {
  const effect = [GROQ_IN_EFFECT];
  assert.equal(canRemove("groq", effect, null), true);
  assert.equal(canRemove("mistral", effect, null), false, "not in effect");
  assert.equal(canRemove("mistral", effect, ["mistral"]), false, "staged only: nothing to remove yet");
  assert.equal(canRemove("groq", effect, ["groq", "mistral"]), true);
  assert.equal(canRemove("groq", effect, ["mistral"]), false, "its removal is already staged");
});
