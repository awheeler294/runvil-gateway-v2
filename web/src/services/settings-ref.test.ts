// Reading the settings schema (`GET /admin/schema`, E-2.3) into the
// Settings reference tab of the API screen (settings-ref.ts, E-2.4, the
// approved sketch sketches/settings-api.html): one group per section or
// list of entries, one row per key with its kind in plain words, meaning,
// "Required", default (decision 514), allowed values, "Takes effect: …" and
// the three marks; a bad field read as "—"; and the filter, where every
// typed word must appear in the section, the key or the meaning. Node's own
// test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type SettingRow, filteredSettings, readSettings, settingLine } from "./settings-ref.ts";

/** What a field that cannot be read shows (api-docs.ts's DASH). */
const DASH = "—";

/** A small schema in the shape of docs/config.schema.json. */
function schema(): Record<string, unknown> {
  return {
    $schema: "https://json-schema.org/draft/2020-12/schema",
    title: "gateway.toml",
    type: "object",
    properties: {
      "config-version": { type: "integer", const: 0, description: "The format version; it must be 0." },
      server: {
        type: "object",
        description: "How the Gateway listens.",
        properties: {
          bind: {
            type: "string",
            description: "The address and port the Gateway listens on.",
            default: "127.0.0.1:0",
            "x-applies": "next_start",
            "x-changeable": false,
          },
          api_key: {
            type: "string",
            description: "The one key programs send.",
            // A secret never shows a default, even one the schema gives.
            default: "made-up-secret",
            "x-applies": "next_start",
            "x-changeable": false,
            writeOnly: true,
          },
          request_monitor: { type: "boolean", description: "Keep recent requests.", default: true, "x-applies": "next_request" },
          lan_port: { type: "integer", minimum: 1, maximum: 65535, description: "The port at home.", default: 8090, "x-applies": "next_start" },
          cors_origins: { type: "array", items: { type: "string" }, description: "Websites allowed.", default: [], "x-applies": "apply" },
          log_level: { type: "string", enum: ["error", "warn", "info"], description: "How much is logged.", default: "info", "x-applies": "apply" },
          cloud_models_url: { type: "string", pattern: "^https://.", description: "Where the sheet comes from.", "x-applies": "next_download" },
          mcp_server: { type: "boolean", description: "The agent tools." },
        },
        additionalProperties: false,
      },
      local: {
        type: "object",
        description: "Local models.",
        properties: {
          llama_backend: { type: "string", enum: ["auto", "cuda"], description: "The old build choice.", "x-no-effect": true },
          scan_dirs: {
            type: "array",
            items: {
              anyOf: [
                { type: "string" },
                { type: "object", properties: { path: { type: "string" }, subfolders: { type: "boolean" } }, required: ["path"] },
              ],
            },
            description: "Extra folders.",
            default: [],
            "x-applies": "apply",
          },
          idle_unload_seconds: {
            anyOf: [
              { type: "integer", const: 0 },
              { type: "integer", minimum: 60 },
            ],
            description: "Unload after this long idle.",
            default: 0,
            "x-applies": "next_load",
          },
          vram_fraction: { type: "number", minimum: 0.1, maximum: 1, description: "Share of a card.", default: 0.97, "x-applies": "next_load" },
          max_queue: { type: "integer", minimum: 1, description: "The longest line.", "x-applies": "soon" },
          broken: "not an object",
        },
      },
      tools: {
        type: "object",
        description: "Tools.",
        properties: {
          web_search: {
            type: "object",
            description: "The web search.",
            properties: {
              provider: { type: "string", enum: ["brave"], description: "The search provider.", "x-applies": "apply" },
              max_count: { type: "integer", minimum: 1, maximum: 255, description: "Most results.", default: 20, "x-applies": "apply" },
            },
            required: ["provider"],
          },
        },
      },
      local_model: {
        type: "array",
        description: "Local models with settings of their own.",
        items: {
          type: "object",
          properties: {
            name: { type: "string", description: "Its name.", "x-applies": "apply" },
            description: { type: "string", description: "Words about it.", default: "", "x-applies": "apply" },
            gpu_layers: {
              anyOf: [
                { type: "string", const: "auto" },
                { type: "integer", minimum: -1, maximum: 999 },
              ],
              description: "Layers on the card.",
              default: "auto",
              "x-applies": "next_load",
            },
            env: { type: "object", additionalProperties: { type: "string" }, description: "Extra variables.", default: {}, "x-applies": "next_start", "x-changeable": false },
            adapters: {
              type: "array",
              maxItems: 8,
              items: { type: "object", properties: { path: { type: "string", minLength: 1 }, scale: { type: "number", minimum: 0, maximum: 2 } }, required: ["path"] },
              description: "Fine-tune adapters.",
              "x-applies": "next_load",
            },
            speculative: {
              type: "object",
              description: "Helper-model decoding.",
              properties: { draft_max: { type: "integer", minimum: 1, maximum: 16, description: "Tokens drafted per step.", "x-applies": "next_load" } },
            },
            vram_gb: { type: "number", description: "Kept from the old format.", "x-no-effect": true },
          },
          required: ["name", "source"],
        },
      },
      stt_model: {
        type: "array",
        description: "Speech models.",
        items: {
          type: "object",
          properties: {
            source: { type: "string", not: { pattern: "^[Hh][Tt][Tt][Pp]://" }, description: "Where it comes from.", "x-applies": "next_start" },
            sha256: { type: "string", pattern: "^[0-9a-f]{64}$", minLength: 64, description: "Its pin.", "x-applies": "next_start" },
          },
        },
      },
    },
  };
}

/** The read schema; fails the test when it does not read. */
function read(): NonNullable<ReturnType<typeof readSettings>> {
  const ref = readSettings(schema());
  assert.ok(ref !== undefined);
  return ref;
}

/** The row `key` of the group `section`. */
function row(section: string, key: string): SettingRow {
  const found = read()
    .sections.find((one) => one.name === section)
    ?.rows.find((one) => one.key === key);
  assert.ok(found !== undefined, `${section} ${key}`);
  return found;
}

test("e2_4_settings_reference_rows_from_the_schema", () => {
  const ref = read();
  // One group per section, nested tables after their parent, lists of entries as [[…]].
  assert.deepEqual(
    ref.sections.map((section) => [section.name, section.rows.map((one) => one.key)]),
    [
      ["Top of the file", ["config-version"]],
      ["[server]", ["bind", "api_key", "request_monitor", "lan_port", "cors_origins", "log_level", "cloud_models_url", "mcp_server"]],
      ["[local]", ["llama_backend", "scan_dirs", "idle_unload_seconds", "vram_fraction", "max_queue", "broken"]],
      ["[tools.web_search]", ["provider", "max_count"]],
      ["[[local_model]]", ["name", "description", "gpu_layers", "env", "adapters", "vram_gb"]],
      ["[local_model.speculative]", ["draft_max"]],
      ["[[stt_model]]", ["source", "sha256"]],
    ],
  );
  assert.equal(ref.total, 26);

  // Kinds in plain words.
  const kinds = (section: string, keys: string[]): string[] => keys.map((key) => row(section, key).kind);
  assert.deepEqual(kinds("[server]", ["bind", "request_monitor", "lan_port", "cors_origins", "log_level"]), [
    "text",
    "true / false",
    "whole number",
    "list of text",
    "choice",
  ]);
  assert.deepEqual(kinds("[local]", ["scan_dirs", "idle_unload_seconds", "vram_fraction", "broken"]), [
    "list of text or tables",
    "whole number",
    "number",
    DASH,
  ]);
  assert.deepEqual(kinds("[[local_model]]", ["gpu_layers", "env", "adapters"]), ["text or whole number", "table", "list of tables"]);
  assert.equal(row("Top of the file", "config-version").kind, "whole number");

  // Meaning; a key without words, or not an object, shows "—".
  assert.equal(row("[server]", "bind").description, "The address and port the Gateway listens on.");
  assert.equal(row("[local]", "broken").description, DASH);

  // Default only when there is one (decision 514); a secret's is "none".
  assert.equal(row("[server]", "bind").defaultValue, "127.0.0.1:0");
  assert.equal(row("[server]", "lan_port").defaultValue, "8090");
  assert.equal(row("[server]", "request_monitor").defaultValue, "true");
  assert.equal(row("[server]", "cors_origins").defaultValue, "[]");
  assert.equal(row("[[local_model]]", "description").defaultValue, '""');
  assert.equal(row("[[local_model]]", "env").defaultValue, "{}");
  assert.equal(row("[server]", "api_key").defaultValue, "none");
  assert.equal(row("[server]", "cloud_models_url").defaultValue, null);

  // Allowed values or range.
  const allowed = (section: string, key: string): string => row(section, key).allowed;
  assert.equal(allowed("Top of the file", "config-version"), "0");
  assert.equal(allowed("[server]", "bind"), "any text");
  assert.equal(allowed("[server]", "request_monitor"), "true, false");
  assert.equal(allowed("[server]", "lan_port"), "1 to 65535");
  assert.equal(allowed("[server]", "log_level"), "error, warn, info");
  assert.equal(allowed("[server]", "cloud_models_url"), "text matching ^https://.");
  assert.equal(allowed("[server]", "cors_origins"), "any");
  assert.equal(allowed("[local]", "idle_unload_seconds"), "0 or at least 60");
  assert.equal(allowed("[local]", "vram_fraction"), "0.1 to 1");
  assert.equal(allowed("[[local_model]]", "gpu_layers"), "auto or -1 to 999");
  // A list of tables, or of text or tables: the tables' keys in the line.
  assert.equal(allowed("[[local_model]]", "adapters"), "at most 8 items, each a table of path (text, required, at least 1 character), scale (number, 0 to 2)");
  assert.equal(allowed("[local]", "scan_dirs"), "each text or a table of path (text, required), subfolders (true / false)");
  assert.equal(allowed("[[stt_model]]", "source"), "text not matching ^[Hh][Tt][Tt][Pp]://");
  assert.equal(allowed("[[stt_model]]", "sha256"), "at least 64 characters, text matching ^[0-9a-f]{64}$");
  assert.equal(allowed("[local]", "broken"), DASH);

  // Required, from the parent's list.
  assert.equal(row("[[local_model]]", "name").required, true);
  assert.equal(row("[[local_model]]", "description").required, false);
  assert.equal(row("[tools.web_search]", "provider").required, true);

  // The small line under the meaning.
  assert.equal(settingLine(row("[server]", "bind")), "Default: 127.0.0.1:0 · Allowed: any text");
  assert.equal(settingLine(row("[server]", "api_key")), "Default: none · Allowed: any text");
  assert.equal(settingLine(row("[tools.web_search]", "provider")), "Required · Allowed: brave");
  assert.equal(settingLine(row("[server]", "cloud_models_url")), "Allowed: text matching ^https://.");

  // Nothing it can read.
  assert.equal(readSettings(null), undefined);
  assert.equal(readSettings({ title: "gateway.toml" }), undefined);
});

test("e2_4_settings_reference_marks", () => {
  // "Takes effect: …" in the sketch's words, the code on hover.
  const applies = (section: string, key: string): [string, string] | null => {
    const mark = row(section, key).applies;
    return mark === null ? null : [mark.words, mark.code];
  };
  assert.deepEqual(applies("[server]", "bind")?.[0], "Takes effect: Next start");
  assert.deepEqual(applies("[server]", "request_monitor")?.[0], "Takes effect: Next request");
  assert.deepEqual(applies("[server]", "cors_origins")?.[0], "Takes effect: Apply");
  assert.deepEqual(applies("[server]", "cloud_models_url")?.[0], "Takes effect: Next download");
  assert.deepEqual(applies("[local]", "vram_fraction")?.[0], "Takes effect: Next load");
  assert.match(applies("[local]", "vram_fraction")?.[1] ?? "", /^x-applies: next_load\./);
  // Missing or unknown: "—"; kept with no effect: no such mark at all.
  assert.deepEqual(applies("[server]", "mcp_server")?.[0], `Takes effect: ${DASH}`);
  assert.deepEqual(applies("[local]", "max_queue")?.[0], `Takes effect: ${DASH}`);
  assert.equal(applies("[local]", "llama_backend"), null);
  assert.equal(applies("[[local_model]]", "vram_gb"), null);

  // The three marks: by hand, secret, no effect; with the code on hover.
  const marks = (section: string, key: string): string[] => row(section, key).marks.map((mark) => mark.words);
  assert.deepEqual(marks("[server]", "bind"), ["Edit gateway.toml by hand"]);
  assert.deepEqual(marks("[server]", "api_key"), ["Edit gateway.toml by hand", "Secret: never shown"]);
  assert.deepEqual(marks("[local]", "llama_backend"), ["Kept, no effect"]);
  assert.deepEqual(marks("[[local_model]]", "env"), ["Edit gateway.toml by hand"]);
  assert.deepEqual(marks("[server]", "request_monitor"), []);
  const secret = row("[server]", "api_key").marks[1];
  assert.equal(secret?.kind, "danger");
  assert.match(secret?.code ?? "", /^writeOnly: true\./);
  assert.match(row("[server]", "bind").marks[0]?.code ?? "", /^x-changeable: false\./);
  assert.match(row("[local]", "llama_backend").marks[0]?.code ?? "", /^x-no-effect: true\./);
});

test("e2_4_settings_filter", () => {
  const ref = read();
  const shown = (filter: string): string[][] => filteredSettings(ref, filter).map((section) => [section.name, ...section.rows.map((one) => one.key)]);
  // Nothing typed: everything.
  assert.equal(filteredSettings(ref, "  ").length, ref.sections.length);
  // By section.
  assert.deepEqual(shown("web_search"), [["[tools.web_search]", "provider", "max_count"]]);
  // By key, any letter case.
  assert.deepEqual(shown("LAN_PORT"), [["[server]", "lan_port"]]);
  // By words; every word must appear (section, key or meaning).
  assert.deepEqual(shown("key programs"), [["[server]", "api_key"]]);
  assert.deepEqual(shown("server listens"), [["[server]", "bind"]]);
  assert.deepEqual(shown("server teleport"), []);
  // Groups left empty go.
  assert.deepEqual(
    shown("model").map((section) => section[0]),
    ["[server]", "[[local_model]]", "[local_model.speculative]", "[[stt_model]]"],
  );
});
