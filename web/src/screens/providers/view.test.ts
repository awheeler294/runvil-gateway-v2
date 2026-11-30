// What Add a model, Remote shows (view.ts; S-20.19, S-20.20, decisions 451,
// 457, 477 and 478): the sheet's states, the kind chips with their counts,
// the provider rows (Anthropic offered since 16.13, Gemini offered), a provider's panel
// with its type and family boxes, its models newest first with ticks,
// snapshot groups, "✓ Added" and "✓ Key set" as in effect. Node's own
// test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  type Choices,
  type Effect,
  LOADING,
  NOTHING_CHOSEN,
  REFRESH,
  REFRESHING,
  SELECT_TEXT,
  SELECT_TITLE,
  type SheetModel,
  type SheetProvider,
  type SheetView,
  providersView,
} from "./view.ts";

function model(id: string, extra: Partial<SheetModel> = {}): SheetModel {
  return {
    id,
    displayName: id,
    family: null,
    variantOf: null,
    variant: null,
    kind: "chat",
    context: 131_072,
    releasedAt: null,
    images: false,
    pdf: false,
    audio: false,
    tools: false,
    thinking: false,
    ...extra,
  };
}

function provider(name: string, models: SheetModel[], extra: Partial<SheetProvider> = {}): SheetProvider {
  return { name, displayName: name, tier: "subprime", status: "ok", openaiBaseUrl: `https://${name}.example/v1`, models, ...extra };
}

const SHEET: SheetView = {
  phase: "ready",
  message: null,
  refreshing: false,
  sheet: {
    generatedAt: "2026-11-24T19:03:46Z",
    providers: [
      provider("anthropic", [model("claude-a")], { displayName: "Anthropic", tier: "prime" }),
      provider("openai", [
        model("gpt-5.2-mini", { family: "gpt-5.2", releasedAt: "2026-10-02", images: true, tools: true, thinking: true }),
        model("gpt-5.2-mini-2026-08-14", { family: "gpt-5.2", releasedAt: "2026-08-14", variantOf: "gpt-5.2-mini", variant: "2026-08-14" }),
        model("gpt-5.2-mini-2026-10-02", { family: "gpt-5.2", releasedAt: "2026-10-02", variantOf: "gpt-5.2-mini", variant: "2026-10-02" }),
        model("gpt-4.1-nano", { family: "gpt-4.1", releasedAt: "2025-04-14", context: 1_047_576, pdf: true }),
        model("gpt-image-2", { kind: "image", family: "gpt-image", releasedAt: "2026-06-10", context: null }),
        model("text-embedding-4", { kind: "embedding", family: "text-embedding", context: 8192 }),
      ], { displayName: "OpenAI", tier: "prime" }),
      provider("gemini", [model("gemini-pro", { audio: true })], { displayName: "Google Gemini", tier: "prime", openaiBaseUrl: "https://generativelanguage.googleapis.com/v1beta/openai" }),
      provider("deepseek", [model("deepseek-chat")], { displayName: "DeepSeek", status: "stale" }),
      provider("quiet", [], { displayName: "Quiet AI", tier: "niche" }),
      provider("whisperco", [model("whisper", { kind: "transcription" })], { displayName: "<b>Whisper</b>", tier: "odd-tier" }),
    ],
  },
};

const EFFECT: Effect = {
  supported: { anthropic: "anthropic", openai: "openai", gemini: "gemini" },
  rows: [{ id: "openai", status: "set", models: [{ upstream: "gpt-4.1-nano" }] }],
};

const NONE: Choices = { bucket: null, selected: null, kind: null, family: null, ticked: [], open: [] };

test("s20_19_the_sheets_states_loading_no_sheet_and_refreshing", () => {
  for (const phase of ["unknown", "loading"] as const) {
    const view = providersView({ phase, sheet: null, message: null, refreshing: false }, EFFECT, NONE);
    assert.equal(view.note, LOADING, phase);
    assert.equal(LOADING, "Loading the cloud model sheet…");
    assert.deepEqual([view.generated, view.chips, view.rows, view.panel], [null, [], [], null]);
    assert.deepEqual(view.refresh, { label: REFRESH, enabled: false });
  }
  const missing = providersView({ phase: "missing", sheet: null, message: "cloud model sheet download failed: timed out", refreshing: false }, EFFECT, NONE);
  assert.equal(missing.note, null);
  assert.equal(missing.message, "cloud model sheet download failed: timed out");
  assert.deepEqual(missing.refresh, { label: "Refresh", enabled: true }, "no sheet: the message, with Refresh");
  const busy = providersView({ ...SHEET, refreshing: true }, EFFECT, NONE);
  assert.deepEqual(busy.refresh, { label: REFRESHING, enabled: false });
  assert.equal(REFRESHING, "Refreshing…");
  assert.equal(busy.rows.length, 6, "the sheet in use stays while a Refresh runs");
  assert.equal(providersView(SHEET, EFFECT, NONE).generated, "Sheet generated 2026-11-24 19:03 UTC");
});

test("s20_19_d477_the_list_offers_anthropic_and_gemini_and_counts_by_kind", () => {
  const view = providersView(SHEET, EFFECT, NONE);
  assert.equal(view.head, "6 providers");
  assert.deepEqual(
    view.rows.map((row) => [row.displayName, row.tierWord, row.count, row.stale, row.noModels]),
    [
      ["Anthropic", "Prime", "1 model", false, false],
      ["OpenAI", "Prime", "6 models", false, false],
      ["Google Gemini", "Prime", "1 model", false, false],
      ["DeepSeek", "Subprime", "1 model", true, false],
      ["Quiet AI", "Niche", "no models", false, true],
      ["<b>Whisper</b>", "odd-tier", "1 model", false, false],
    ],
  );
  assert.deepEqual(view.rows[0]?.mark, { kind: "letters", text: "AN" }, "no allowed logo (decision 478)");
  assert.deepEqual(view.rows[1]?.mark, { kind: "logo", file: "icons/providers/openai.svg", tile: "light", rounded: false });
  assert.deepEqual(view.rows[2]?.mark, { kind: "letters", text: "GO" });
  assert.deepEqual(
    view.chips.map((chip) => `${chip.label} ${chip.count}${chip.on ? " on" : ""}`),
    ["All 6 on", "Chat 4", "Image 1", "Video 0", "Speech to text 1", "Text to speech 0", "Embedding 1", "Classify 0"],
  );
  const images = providersView(SHEET, EFFECT, { ...NONE, bucket: "image" });
  assert.equal(images.head, "1 provider");
  assert.deepEqual(images.rows.map((row) => row.name), ["openai"]);
  assert.equal(images.chips.find((chip) => chip.on)?.label, "Image");
  const video = providersView(SHEET, EFFECT, { ...NONE, bucket: "video" });
  assert.deepEqual([video.head, video.empty], ["0 providers", "No providers serve Video yet."]);
  assert.equal(view.empty, null);
});

test("s20_19_nothing_chosen_shows_select_a_provider", () => {
  const view = providersView(SHEET, EFFECT, NONE);
  assert.equal(view.panel, null);
  assert.deepEqual(NOTHING_CHOSEN, { title: SELECT_TITLE, text: SELECT_TEXT });
  assert.equal(SELECT_TITLE, "Select a provider");
  assert.equal(SELECT_TEXT, "Pick a provider on the left to see its models and add it.");
  assert.equal(providersView(SHEET, EFFECT, { ...NONE, selected: "anthropic" }).panel?.displayName, "Anthropic", "Anthropic can be chosen (16.13)");
  const own: SheetView = { ...SHEET, sheet: { generatedAt: "2026-11-24T19:03:46Z", providers: [provider("skyai", [model("sky")], { openaiBaseUrl: null })] } };
  const unreachable = providersView(own, { ...EFFECT, supported: { skyai: "skyformat" } }, { ...NONE, selected: "skyai" });
  assert.deepEqual([unreachable.rows, unreachable.panel], [[], null], "a provider the Gateway can't talk to at all is hidden");
  assert.equal(providersView(SHEET, EFFECT, { ...NONE, selected: "gone" }).panel, null);
});

test("s20_19_a_providers_panel_type_and_family_boxes_models_newest_first", () => {
  const view = providersView(SHEET, EFFECT, { ...NONE, selected: "openai" });
  assert.equal(view.rows.find((row) => row.selected)?.name, "openai");
  const panel = view.panel;
  assert.ok(panel !== null);
  assert.deepEqual([panel.displayName, panel.tierWord, panel.count, panel.live, panel.staleNote], ["OpenAI", "Prime", "6 models", "live", null]);
  assert.deepEqual(panel.kinds.map((kind) => kind.label), ["Chat", "Image", "Embedding"], "Chat first");
  assert.equal(panel.kind, "chat");
  assert.deepEqual(panel.families, ["gpt-4.1", "gpt-5.2"], "the chosen type's families");
  assert.equal(panel.family, null);
  assert.equal(panel.allFamilies, "All families");
  assert.equal(panel.add, "＋ Add selected (0 of 6)");
  assert.equal(panel.keySet, true, "✓ Key set: openai's connection in effect has its key");
  assert.deepEqual(
    panel.rows?.map((row) => [row.id, row.label, row.kind, row.date, row.context, row.abilities.join(" "), row.added, row.snapshots]),
    [
      ["gpt-5.2-mini", "gpt-5.2-mini", "Chat", "2026-10-02", "131K ctx", "Vision Tools Thinking", false, 2],
      ["gpt-4.1-nano", "gpt-4.1-nano", "Chat", "2025-04-14", "1M ctx", "Docs", true, 0],
    ],
  );

  const family = providersView(SHEET, EFFECT, { ...NONE, selected: "openai", family: "gpt-4.1" }).panel;
  assert.deepEqual(family?.rows?.map((row) => row.id), ["gpt-4.1-nano"]);
  assert.equal(family?.family, "gpt-4.1");
  const image = providersView(SHEET, EFFECT, { ...NONE, selected: "openai", kind: "image", family: "gpt-4.1" }).panel;
  assert.deepEqual([image?.kind, image?.family, image?.families], ["image", null, ["gpt-image"]], "a family not of the type reads as all");
  assert.deepEqual(image?.rows?.map((row) => [row.id, row.context]), [["gpt-image-2", ""]]);
  const chip = providersView(SHEET, EFFECT, { ...NONE, bucket: "embedding", selected: "openai" }).panel;
  assert.equal(chip?.kind, "embedding", "the chosen kind chip picks the type box");
  const odd = providersView(SHEET, EFFECT, { ...NONE, selected: "openai", kind: "video" }).panel;
  assert.equal(odd?.kind, "chat", "a type the provider lacks reads as its first");
});

test("s20_19_snapshots_open_under_their_model_labelled_by_variant", () => {
  const panel = providersView(SHEET, EFFECT, { ...NONE, selected: "openai", open: ["gpt-5.2-mini"] }).panel;
  assert.deepEqual(
    panel?.rows?.map((row) => [row.id, row.label, row.snapshot, row.open]),
    [
      ["gpt-5.2-mini", "gpt-5.2-mini", false, true],
      ["gpt-5.2-mini-2026-10-02", "2026-10-02", true, false],
      ["gpt-5.2-mini-2026-08-14", "2026-08-14", true, false],
      ["gpt-4.1-nano", "gpt-4.1-nano", false, false],
    ],
  );
});

test("s20_19_s20_20_ticks_count_and_added_follows_what_is_in_effect", () => {
  const ticked = ["gpt-5.2-mini", "gpt-image-2", "gpt-4.1-nano", "not-of-openai"];
  const panel = providersView(SHEET, EFFECT, { ...NONE, selected: "openai", ticked }).panel;
  assert.equal(panel?.add, "＋ Add selected (2 of 6)", "an added model or another's isn't counted; a hidden tick is");
  assert.deepEqual(panel?.rows?.map((row) => [row.id, row.ticked]), [["gpt-5.2-mini", true], ["gpt-4.1-nano", false]]);
  const none = providersView(SHEET, { supported: {}, rows: [] }, { ...NONE, selected: "openai" }).panel;
  assert.equal(none?.keySet, false);
  assert.equal(none?.rows?.some((row) => row.added), false);
  const noKey = providersView(SHEET, { supported: {}, rows: [{ id: "openai", status: "missing", models: [] }] }, { ...NONE, selected: "openai" }).panel;
  assert.equal(noKey?.keySet, false);
});

test("s20_19_d457_a_stale_provider_and_one_with_no_models", () => {
  const stale = providersView(SHEET, EFFECT, { ...NONE, selected: "deepseek" }).panel;
  assert.deepEqual([stale?.live, stale?.staleNote], ["stale", "Catalog is stale. Models will populate once this provider is refreshed."]);
  const empty = providersView(SHEET, EFFECT, { ...NONE, selected: "quiet" }).panel;
  assert.deepEqual([empty?.count, empty?.rows, empty?.kinds, empty?.kind], ["no models", null, [], null]);
});

test("s20_20_the_panels_key_box_question_and_remove_follow_the_choices", () => {
  const openai = { ...NONE, selected: "openai" };
  const plain = providersView(SHEET, EFFECT, openai).panel;
  assert.deepEqual(
    [plain?.keyBox, plain?.question, plain?.message, plain?.remove, plain?.busy, plain?.canAdd],
    [null, null, null, true, false, false],
  );
  const asking = providersView(SHEET, EFFECT, { ...openai, asking: true, ticked: ["gpt-5.2-mini"] }).panel;
  assert.equal(asking?.question, "Remove OpenAI? Its key and its 1 model are removed when you apply the changes.");
  assert.equal(asking?.canAdd, true);
  assert.equal(providersView(SHEET, EFFECT, { ...openai, staged: ["gemini"] }).panel?.remove, false, "its removal is staged");
  const entering = providersView(SHEET, EFFECT, { ...openai, entering: true, keyMessage: "Enter a key to connect.", busy: true }).panel;
  assert.deepEqual(entering?.keyBox, {
    label: "OpenAI API key",
    placeholder: "Paste your OpenAI API key",
    note: "The key is kept by the Gateway, encrypted, and never shown again.",
    message: "Enter a key to connect.",
  });
  assert.deepEqual([entering?.busy, entering?.canAdd], [true, false]);
  assert.equal(providersView(SHEET, EFFECT, { ...NONE, selected: "gemini" }).panel?.remove, false, "not connected");
});
