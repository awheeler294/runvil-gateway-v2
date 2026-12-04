// Reading `GET /admin/config`'s `settings` (S-2.6) into the Gateway
// section's rows (S-20.25): the plain settings of [server], [timeouts],
// [local], [downloads], [hf] and [ui], each with its value, when a change
// takes effect and where its value comes from. Left out: secrets (they have
// a status, not a value), settings that carry a report (the cache's place,
// home-network access, the public address, scan folders: their own screens
// show them) and values that are lists or tables.

import { type Loose, at, loose, objectOf, text } from "../../services/fields.ts";
import type { SettingEntry } from "../../types/api.ts";
import { nameOf } from "./words.ts";

/** The sections listed, in order. */
const SECTIONS = ["server", "timeouts", "local", "downloads", "hf", "ui"];

/** Keys of an entry that mark a report or a secret. */
const REPORT_KEYS = ["state", "address", "error", "exists", "folders", "free_bytes", "home_dir", "hub_dir", "set_by", "status", "hint", "writable"];

/** One setting as listed. */
export interface GatewayRow {
  /** `<section>.<key>`. */
  readonly key: string;
  /** Its name, and its key shown small beneath (`null` when the key is the name). */
  readonly name: string;
  readonly keyLine: string | null;
  /** The value in effect, as text. */
  readonly value: string;
  /** The value as the Gateway sent it: a number stays a number. */
  readonly kind: unknown;
  readonly editable: boolean;
  /** When a change takes effect: "apply", "next request", "next load", … */
  readonly applies: string;
  /** "Default …. From …." or why it can't be changed. */
  readonly note: string;
}

const SOURCES: Readonly<Record<string, string>> = {
  default: "the default",
  file: "gateway.toml",
  environment: "an environment variable",
  command_line: "the command line",
  stored: "the saved settings",
};

function show(value: unknown): string {
  return typeof value === "string" ? value : JSON.stringify(value);
}

function scalar(value: unknown): boolean {
  return typeof value === "string" || typeof value === "number" || typeof value === "boolean";
}

function row(key: string, one: Loose<SettingEntry>): GatewayRow | undefined {
  if (!scalar(one.value) || REPORT_KEYS.some((name) => name in one)) {
    return undefined;
  }
  const source = text(one.source, "default");
  const editable = one.changeable === true;
  const fixed = source === "environment" ? "Set by an environment variable." : "Change this by editing gateway.toml.";
  const note = `Default ${show(one.default)}. ${editable ? `From ${SOURCES[source] ?? source}.` : fixed}`;
  return { key, ...nameOf(key), value: show(one.value), kind: one.value, editable, applies: text(one.applies, "").replaceAll("_", " "), note };
}

/** The rows of `config` (a `GET /admin/config` answer): empty when it has no settings. */
export function readGateway(config: unknown): GatewayRow[] {
  const settings = objectOf(loose<{ settings: unknown }>(config).settings);
  if (settings === undefined) {
    return [];
  }
  const rows: GatewayRow[] = [];
  for (const section of SECTIONS) {
    for (const key of Object.keys(settings).filter((name) => name.startsWith(`${section}.`))) {
      const made = objectOf(at(settings, key)) === undefined ? undefined : row(key, loose<SettingEntry>(at(settings, key)));
      if (made !== undefined) {
        rows.push(made);
      }
    }
  }
  return rows;
}

/**
 * A typed value as the kind the setting has: a number for a number, `true`
 * or `false` for a switch; anything else stays text, and the Gateway refuses
 * a wrong one with its own words.
 */
export function valueFor(typed: string, kind: unknown): unknown {
  const trimmed = typed.trim();
  if (typeof kind === "number" && trimmed !== "" && Number.isFinite(Number(trimmed))) {
    return Number(trimmed);
  }
  if (typeof kind === "boolean" && (trimmed === "true" || trimmed === "false")) {
    return trimmed === "true";
  }
  return typed;
}
