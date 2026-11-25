// The cloud model sheet read field by field (sheet-read.ts, decision 456):
// a bad entry is left out or read as empty, never breaking the list
// (S-20.19, C-14.1). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type SheetModel, readSheet } from "./sheet-read.ts";

/** One model as the sheet publishes it (C-14.1). */
const MINI = {
  id: "gpt-4o-mini",
  display_name: "GPT-4o mini",
  family: "gpt-4o",
  variant_of: null,
  variant: null,
  kind: "chat",
  context_window: 128000,
  max_output: 16384,
  languages: [],
  images: true,
  pdf_input: false,
  video_input: false,
  audio_input: false,
  batch: true,
  citations: false,
  code_execution: false,
  structured_outputs: true,
  tool_calling: true,
  thinking: { supported: false, enabled: false, adaptive: false },
  effort_levels: [],
  default_effort: null,
  pricing: null,
  deprecation: null,
  released_at: "2024-07-18",
};

const MINI_READ: SheetModel = {
  id: "gpt-4o-mini",
  displayName: "GPT-4o mini",
  family: "gpt-4o",
  variantOf: null,
  variant: null,
  kind: "chat",
  context: 128000,
  releasedAt: "2024-07-18",
  images: true,
  pdf: false,
  audio: false,
  tools: true,
  thinking: false,
};

const OPENAI = {
  display_name: "OpenAI",
  tier: "prime",
  status: "ok",
  fetched_at: "2026-11-24T06:00:00Z",
  openai_base_url: "https://api.openai.com/v1",
  env_vars: [{ name: "OPENAI_API_KEY", role: "key", default: null }],
  models: [MINI],
};

test("s20_19_s16_30_the_sheet_is_read_with_its_providers_and_models", () => {
  assert.deepEqual(readSheet({ schema_version: 1, generated_at: "2026-11-24T06:00:00Z", providers: { openai: OPENAI } }), {
    generatedAt: "2026-11-24T06:00:00Z",
    providers: [
      {
        name: "openai",
        displayName: "OpenAI",
        tier: "prime",
        status: "ok",
        openaiBaseUrl: "https://api.openai.com/v1",
        models: [MINI_READ],
      },
    ],
  });
});

test("s20_19_a_bad_entry_never_breaks_the_list", () => {
  for (const bad of [undefined, null, 3, "x", [], {}, { providers: [] }, { providers: null }]) {
    assert.equal(readSheet(bad), undefined, JSON.stringify(bad));
  }
  const sheet = readSheet({
    generated_at: 5,
    providers: {
      "bad name": OPENAI,
      "../x": OPENAI,
      empty: null,
      odd: {
        display_name: 4,
        tier: null,
        status: [],
        openai_base_url: "",
        models: [
          null,
          {},
          { id: "" },
          { id: 3 },
          {
            id: "m1",
            display_name: "",
            family: 9,
            variant_of: "",
            variant: 2,
            kind: null,
            context_window: -1,
            released_at: 20240101,
            images: "yes",
            thinking: { supported: "true" },
          },
          { ...MINI, id: "m2", context_window: 1.5, thinking: { supported: true }, pdf_input: true, audio_input: true },
        ],
      },
      nomodels: { display_name: "No models", models: "x" },
    },
  });
  assert.deepEqual(sheet, {
    generatedAt: null,
    providers: [
      {
        name: "odd",
        displayName: "odd",
        tier: "",
        status: "",
        openaiBaseUrl: null,
        models: [
          {
            id: "m1",
            displayName: "m1",
            family: null,
            variantOf: null,
            variant: null,
            kind: "chat",
            context: null,
            releasedAt: null,
            images: false,
            pdf: false,
            audio: false,
            tools: false,
            thinking: false,
          },
          { ...MINI_READ, id: "m2", context: null, pdf: true, audio: true, thinking: true },
        ],
      },
      { name: "nomodels", displayName: "No models", tier: "", status: "", openaiBaseUrl: null, models: [] },
    ],
  });
});
