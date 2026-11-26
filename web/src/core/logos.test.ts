// A provider's mark on Add a model, Remote (logos.ts; S-20.19, decisions
// 477 and 478): the real logo of the seven providers with one from an
// allowed source, each on the tile its rules need, and the two-letter
// mark for every other. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { LIST_SIZE, PANEL_SIZE, RUNVIL_MARK_SIZE, letters, markOf } from "./logos.ts";

test("s20_19_the_seven_allowed_logos_each_on_its_own_tile", () => {
  assert.deepEqual(markOf("openai", "OpenAI"), { kind: "logo", file: "icons/providers/openai.svg", tile: "light", rounded: false });
  assert.deepEqual(markOf("baidu", "Baidu"), { kind: "logo", file: "icons/providers/baidu.svg", tile: "light", rounded: false });
  for (const name of ["openrouter", "mistral", "elevenlabs", "deepgram"]) {
    assert.deepEqual(markOf(name, name), { kind: "logo", file: `icons/providers/${name}.svg`, tile: "dark", rounded: false }, name);
  }
  assert.deepEqual(markOf("soniox", "Soniox"), { kind: "logo", file: "icons/providers/soniox.svg", tile: "dark", rounded: true });
});

test("s20_19_every_other_provider_keeps_the_two_letter_mark", () => {
  for (const [name, shown, mark] of [
    ["anthropic", "Anthropic", "AN"],
    ["gemini", "Google Gemini", "GO"],
    ["groq", "Groq", "GR"],
    ["deepseek", "DeepSeek", "DE"],
    ["qwen", "Qwen", "QW"],
    ["xai", "xAI", "XA"],
    ["OpenAI", "Not the sheet's name", "NO"],
    ["odd", "<b>&</b>", "BB"],
    ["blank", "", "BL"],
    ["x", "··", "X"],
  ] as const) {
    assert.deepEqual(markOf(name, shown), { kind: "letters", text: mark }, name);
  }
  assert.equal(letters("é Ünicode"), "ÉÜ", "letters of any language");
  assert.equal(letters("—", "z9"), "Z9");
});

test("s20_19_no_logo_is_larger_than_runvils_own_mark", () => {
  assert.equal(RUNVIL_MARK_SIZE, 32);
  assert.ok(LIST_SIZE <= RUNVIL_MARK_SIZE && PANEL_SIZE <= RUNVIL_MARK_SIZE);
});
