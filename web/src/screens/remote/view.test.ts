// What the Remote page shows (view.ts; S-20.14, with the connections as
// heading rows in its list as the approved sketch version 2 draws them,
// decisions 479 and 480): the kind chips with their counts, each
// connection with its models under it, the key chip, the model's and the
// connection's panel, "No connections yet.", and the marks (decision 478).
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Endpoints, NO_CONNECTIONS, type Online, type OnlineRow, type RemoteChoices, contextTag, headText, keyChip, remoteView } from "./view.ts";

const row = (name: string, endpoint: string | null, more: Partial<OnlineRow> = {}): OnlineRow => ({
  name,
  kind: "chat",
  context: 131_072,
  images: false,
  upstream: name.slice(name.indexOf("/") + 1),
  endpoint,
  endpoints: endpoint === null ? [] : [endpoint],
  keyStatus: "set",
  hint: "x",
  ...more,
});

const ONLINE: Online = {
  known: true,
  rows: [
    row("openai/gpt-5.2-mini", "openai", { context: 400_000, images: true }),
    row("lmstudio/qwen3-8b", "lmstudio", { context: 32_768, keyStatus: "missing", hint: null }),
    row("openai/whisper-1", "openai", { kind: "transcription", context: null }),
  ],
};

const EFFECT: Endpoints = {
  known: true,
  revision: "r1",
  supported: {},
  rows: [
    {
      id: "openai",
      protocol: "openai",
      baseUrl: "https://api.openai.com/v1",
      status: "set",
      hint: "sk-…7f3a",
      models: [
        { name: "openai/gpt-5.2-mini", upstream: "gpt-5.2-mini" },
        { name: "openai/whisper-1", upstream: "whisper-1" },
      ],
    },
    { id: "lmstudio", protocol: "openai", baseUrl: "http://localhost:1234/v1", status: "missing", hint: null, models: [{ name: "lmstudio/qwen3-8b", upstream: "qwen3-8b" }] },
  ],
};

const NONE: RemoteChoices = { filter: null, selection: null };

test("s20_14_the_kind_chips_count_the_online_models_of_each_kind", () => {
  const view = remoteView(ONLINE, EFFECT, NONE);
  assert.deepEqual(
    view.chips.map((chip) => `${chip.label} ${chip.count}${chip.on ? " (on)" : ""}`),
    ["All 3 (on)", "Chat 2", "Image 0", "Video 0", "Speech to text 1", "Text to speech 0", "Embedding 0", "Classify 0"],
  );
  const chat = remoteView(ONLINE, EFFECT, { filter: "chat", selection: null });
  assert.equal(chat.chips.find((chip) => chip.on)?.label, "Chat");
  assert.deepEqual(chat.chips[0], { kind: null, label: "All", count: 3, on: false });
});

test("s20_14_s20_26_each_connection_is_a_heading_row_with_its_models_under_it", () => {
  const view = remoteView(ONLINE, EFFECT, NONE);
  // In the order of their names, as the sketch draws them.
  assert.deepEqual(
    view.connections.map((one) => [one.id, one.protocol, one.baseUrl, one.key.label, one.models.map((model) => model.name)]),
    [
      ["lmstudio", "openai", "http://localhost:1234/v1", "No key", ["lmstudio/qwen3-8b"]],
      ["openai", "openai", "https://api.openai.com/v1", "Key set", ["openai/gpt-5.2-mini", "openai/whisper-1"]],
    ],
  );
  const [lmstudio, openai] = view.connections;
  assert.deepEqual(openai?.models[0], {
    name: "openai/gpt-5.2-mini",
    text: "openai/gpt-5.2-mini",
    whole: null,
    sub: "openai · key set",
    context: "400K ctx",
    mark: { kind: "logo", file: "icons/providers/openai.svg", tile: "light", rounded: false },
    connection: "openai",
    selected: false,
  });
  assert.equal(lmstudio?.models[0]?.sub, "lmstudio");
  assert.deepEqual(lmstudio?.mark, { kind: "letters", text: "LM" });
  assert.equal(openai?.models[1]?.context, "");
  assert.equal(view.head, "2 connections · 3 models");
  assert.equal(view.empty, null);
});

test("s20_14_a_kind_filter_keeps_every_connection_and_shows_only_its_models_of_that_kind", () => {
  const view = remoteView(ONLINE, EFFECT, { filter: "transcription", selection: null });
  assert.deepEqual(
    view.connections.map((one) => [one.id, one.models.map((model) => model.name)]),
    [
      ["lmstudio", []],
      ["openai", ["openai/whisper-1"]],
    ],
  );
  assert.equal(view.head, "2 connections · 1 model");
});

test("s20_14_the_first_model_shown_is_selected_until_another_is_chosen", () => {
  const first = remoteView(ONLINE, EFFECT, NONE);
  assert.equal(first.connections[0]?.models[0]?.selected, true);
  assert.deepEqual(first.panel, {
    kind: "model",
    name: "lmstudio/qwen3-8b",
    sub: "lmstudio",
    mark: { kind: "letters", text: "LM" },
    tags: [
      { label: "33K context", vision: false },
      { label: "Chat", vision: false },
    ],
    upstream: "qwen3-8b",
  });
  const chosen = remoteView(ONLINE, EFFECT, { filter: null, selection: { kind: "model", connection: "openai", name: "openai/gpt-5.2-mini" } });
  assert.equal(chosen.connections[0]?.models[0]?.selected, false);
  assert.equal(chosen.connections[1]?.models[0]?.selected, true);
  assert.deepEqual(chosen.panel?.kind === "model" ? chosen.panel.tags : null, [
    { label: "400K context", vision: false },
    { label: "Vision", vision: true },
    { label: "Chat", vision: false },
  ]);
  // A choice the filter hides gives way to the first model shown.
  const hidden = remoteView(ONLINE, EFFECT, { filter: "transcription", selection: { kind: "model", connection: "openai", name: "openai/gpt-5.2-mini" } });
  assert.equal(hidden.panel?.kind === "model" ? hidden.panel.name : null, "openai/whisper-1");
  assert.deepEqual(hidden.panel?.kind === "model" ? hidden.panel.tags : null, [{ label: "Speech to text", vision: false }]);
});

test("s20_14_s20_26_a_chosen_connection_shows_its_address_key_hint_and_models_in_the_panel", () => {
  const view = remoteView(ONLINE, EFFECT, { filter: null, selection: { kind: "connection", id: "openai" } });
  assert.equal(view.connections[1]?.selected, true);
  assert.equal(
    view.connections.flatMap((one) => one.models).some((model) => model.selected),
    false,
    "no model is selected while a connection is",
  );
  assert.deepEqual(view.panel, {
    kind: "connection",
    id: "openai",
    protocol: "openai",
    baseUrl: "https://api.openai.com/v1",
    key: { label: "Key set", tone: "set" },
    hint: "sk-…7f3a",
    mark: { kind: "logo", file: "icons/providers/openai.svg", tile: "light", rounded: false },
    models: [
      { name: "openai/gpt-5.2-mini", upstream: "gpt-5.2-mini" },
      { name: "openai/whisper-1", upstream: "whisper-1" },
    ],
    question: null,
    busy: false,
    remove: true,
  });
  const staged = remoteView(ONLINE, EFFECT, { filter: null, selection: { kind: "connection", id: "openai" }, staged: ["groq"] }).panel;
  assert.equal(staged?.kind === "connection" ? staged.remove : null, false, "s20_26: its removal is staged");
  const asked = remoteView(ONLINE, EFFECT, { filter: null, selection: { kind: "connection", id: "openai" }, asking: true, busy: true }).panel;
  assert.deepEqual(
    asked?.kind === "connection" ? [asked.question, asked.busy] : null,
    ["Remove openai? Its key and its 2 models are removed when you apply the changes.", true],
    "s20_20: Remove asks first",
  );
  // A connection no longer in effect gives way to the first model shown.
  const gone = remoteView(ONLINE, EFFECT, { filter: null, selection: { kind: "connection", id: "groq" } });
  assert.equal(gone.panel?.kind, "model");
});

test("s20_14_no_connections_yet_and_nothing_before_the_first_answer", () => {
  const empty = remoteView({ known: true, rows: [] }, { ...EFFECT, rows: [] }, NONE);
  assert.equal(empty.empty, NO_CONNECTIONS);
  assert.equal(NO_CONNECTIONS, "No connections yet.");
  assert.equal(empty.head, "0 connections · 0 models");
  assert.equal(empty.panel, null);
  const unknown = remoteView({ known: false, rows: [] }, { ...EFFECT, known: false, rows: [] }, NONE);
  assert.equal(unknown.known, false);
  assert.equal(unknown.empty, null);
  assert.equal(unknown.head, "");
});

test("s20_14_a_model_whose_connection_is_not_listed_is_shown_after_the_connections", () => {
  const online: Online = { known: true, rows: [...ONLINE.rows, row("stray/one", "stray", { keyStatus: null, hint: null }), row("none", null)] };
  const view = remoteView(online, EFFECT, NONE);
  assert.deepEqual(
    view.others.map((model) => [model.name, model.sub]),
    [
      ["stray/one", "stray"],
      ["none", ""],
    ],
  );
  assert.equal(view.head, "2 connections · 5 models");
});

test("s20_14_s20_26_a_model_of_two_connections_is_listed_under_each_and_chosen_under_one", () => {
  const shared = row("shared/x", "openai", { endpoints: ["openai", "lmstudio"] });
  const online: Online = { known: true, rows: [shared] };
  const view = remoteView(online, EFFECT, NONE);
  assert.deepEqual(
    view.connections.map((one) => one.models.map((model) => [model.connection, model.sub, model.mark.kind])),
    [[["lmstudio", "lmstudio", "letters"]], [["openai", "openai · key set", "logo"]]],
  );
  assert.equal(view.head, "2 connections · 1 model", "one model, listed twice");
  // Choosing it under openai lights only that row, and the panel speaks of openai.
  const chosen = remoteView(online, EFFECT, { filter: null, selection: { kind: "model", connection: "openai", name: "shared/x" } });
  assert.deepEqual(
    chosen.connections.map((one) => one.models.map((model) => model.selected)),
    [[false], [true]],
  );
  assert.equal(chosen.panel?.kind === "model" ? chosen.panel.sub : null, "openai · key set");
  assert.equal(chosen.panel?.kind === "model" ? chosen.panel.mark.kind : null, "logo");
  // Two connections each holding a model of one name: the one clicked is the one shown.
  const twins: Online = { known: true, rows: [row("same", "openai"), row("same", "lmstudio", { keyStatus: "missing", upstream: "other" })] };
  const second = remoteView(twins, EFFECT, { filter: null, selection: { kind: "model", connection: "openai", name: "same" } });
  assert.deepEqual(
    second.connections.map((one) => one.models.map((model) => model.selected)),
    [[false], [true]],
  );
  assert.equal(second.panel?.kind === "model" ? second.panel.upstream : null, "same");
});

test("s20_14_no_connections_yet_shows_whenever_there_is_no_connection", () => {
  const view = remoteView({ known: true, rows: [row("stray/one", "stray")] }, { ...EFFECT, rows: [] }, NONE);
  assert.equal(view.empty, NO_CONNECTIONS);
  assert.deepEqual(view.others.map((model) => model.name), ["stray/one"]);
});

test("s20_14_a_long_name_is_cut_at_30_characters_with_the_whole_on_hover", () => {
  const long = "openai/a-very-long-model-name-indeed-2026";
  const view = remoteView({ known: true, rows: [row(long, "openai")] }, EFFECT, NONE);
  const model = view.connections[1]?.models[0];
  assert.equal(model?.text, `${long.slice(0, 30)}…`);
  assert.equal(model?.whole, long);
});

test("s20_14_s20_26_the_key_chip_context_tag_and_head_words", () => {
  assert.deepEqual(keyChip("set"), { label: "Key set", tone: "set" });
  assert.deepEqual(keyChip("missing"), { label: "No key", tone: "missing" });
  assert.deepEqual(keyChip("reenter"), { label: "Enter again", tone: "reenter" });
  assert.equal(contextTag(131_072), "131K context");
  assert.equal(contextTag(1_048_576), "1M context");
  assert.equal(contextTag(null), null);
  assert.equal(headText(1, 1), "1 connection · 1 model");
  assert.equal(headText(3, 0), "3 connections · 0 models");
});
