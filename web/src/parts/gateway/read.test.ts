// The Gateway section's list (read.ts, S-20.25): the settings of [server],
// [timeouts], [local], [downloads], [hf] and [ui] as the owner's approved
// sketch (sketches/stop-button.html) has them: key, value or box, when a
// change takes effect, and where the value comes from. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { readGateway, valueFor } from "./read.ts";

const entry = (value: unknown, more: Record<string, unknown> = {}): Record<string, unknown> => ({
  value,
  default: value,
  source: "default",
  applies: "next_request",
  changeable: true,
  ...more,
});

test("s20_25_gateway_rows_are_the_scalar_settings_of_the_six_sections_in_order", () => {
  const rows = readGateway({
    settings: {
      "ui.theme": entry("dark"),
      "local.max_loaded_models": entry(1, { applies: "next_load" }),
      "server.bind": entry("127.0.0.1:0", { changeable: false, source: "file", applies: "next_start" }),
      "hf.base_url": entry("https://huggingface.co", { changeable: false, source: "environment", applies: "next_start" }),
      "timeouts.first_token_seconds": entry(1200, { source: "file", default: 600 }),
      "local.scan_dirs": entry([], { folders: [] }),
      "server.public_tunnel": entry(false, { state: "off" }),
      "hf.cache_dir": entry("C:\hf", { exists: true, free_bytes: 5 }),
      "endpoint.a.api_key": { status: "set", hint: "…1234", source: "stored", applies: "apply", changeable: true, default: null },
      "tools.web_search.enabled": entry(true),
      "downloads.speed_limit_mbps": entry(0, { applies: "apply" }),
    },
  });
  assert.deepEqual(
    rows.map((row) => row.key),
    ["server.bind", "timeouts.first_token_seconds", "local.max_loaded_models", "downloads.speed_limit_mbps", "hf.base_url", "ui.theme"],
    "no report settings, secrets, lists or other sections",
  );
  const bind = rows[0];
  assert.deepEqual([bind?.editable, bind?.value, bind?.applies, bind?.note], [false, "127.0.0.1:0", "next start", "Default 127.0.0.1:0. Change this by editing gateway.toml."]);
  assert.equal(rows[4]?.note, "Default https://huggingface.co. Set by an environment variable.");
  assert.equal(rows[1]?.note, "Default 600. From gateway.toml.");
  assert.equal(rows[2]?.note, "Default 1. From the default.");
  assert.equal(rows[2]?.editable, true);
  // The names the owner approved in the sketch; a key with none shows the key alone.
  assert.deepEqual([bind?.name, bind?.keyLine], ["Listen address", "server.bind"]);
  assert.deepEqual([rows[2]?.name, rows[2]?.keyLine], ["Models loaded at once", "local.max_loaded_models"]);
  assert.deepEqual([rows[5]?.name, rows[5]?.keyLine], ["ui.theme", null]);
  assert.equal(rows[3]?.applies, "apply");
});

test("s20_25_gateway_rows_read_nothing_odd_as_a_row", () => {
  assert.deepEqual(readGateway(undefined), []);
  assert.deepEqual(readGateway({ settings: 3 }), []);
  assert.deepEqual(readGateway({ settings: { "server.x": 5, "server.y": entry({ a: 1 }) } }), []);
});

test("s20_25_a_typed_value_is_read_as_the_kind_the_setting_has", () => {
  assert.equal(valueFor("5", 1), 5);
  assert.equal(valueFor(" 2.5 ", 1), 2.5);
  assert.equal(valueFor("abc", 1), "abc", "the Gateway refuses it with its own words");
  assert.equal(valueFor("", 1), "");
  assert.equal(valueFor("true", false), true);
  assert.equal(valueFor("false", false), false);
  assert.equal(valueFor("yes", false), "yes");
  assert.equal(valueFor("x", "a"), "x");
});
