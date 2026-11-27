// The links from red errors to a log (decision 538; PLAN-28.md, proposed
// decision 5): a model that failed to load links to that model's newest
// model server log, `llama-<safe name>-<port>.log` (S-1.12), with the lines
// its error quotes (S-1.10, S-1.11) marked red; a model server that could
// not start at all (its error quotes no output) and an Apply that failed
// (500, S-2.9) link to the Gateway's current log; other errors get no link
// (a refused setting, a cancelled Apply). The chosen target is kept in the
// page's memory, never in the address, and the page goes to `#/logs`,
// where the Logs screen takes it; one not taken within [`KEEP_MS`] is
// dropped, so a later visit to Logs never uses a stale one. Inside Workshop's panel no link is
// shown: the log routes answer the sign-in cookie only (S-21.2).

import type { NoticeExtra } from "../core/notices.ts";
import type { Mode } from "../core/registry.ts";
import type { Stop } from "../core/store.ts";
import type { LogSource } from "./logs.ts";

export type { LogSource };

/** Where a link goes. */
export type LogTarget =
  | { readonly kind: "model"; readonly name: string; readonly quoted: readonly string[] }
  | { readonly kind: "gateway" };

/** The words in place of a link inside Workshop's panel (the sketch). */
export const IN_PANEL = "To see its whole log, open Settings in a browser from the tray.";

/** The Logs screen's address (decision 538). */
export const LOGS_ADDRESS = "#/logs";

/** How long a target waits for the Logs screen to take it. */
export const KEEP_MS = 5_000;

/** What a load error writes before the model server's last lines (S-1.10). */
const LAST_OUTPUT = "Last output:";

/** Colour codes, which the log routes remove from a line (S-21.8). */
const COLOUR = /\u001b\[[0-9;?]*[A-Za-z]/g;

/**
 * `<safe name>` (S-1.12), as the Gateway makes it: every character other
 * than ASCII letters, digits, `-` and `.` becomes `_`.
 */
export function safeName(name: string): string {
  return Array.from(name, (one) => (/^[A-Za-z0-9.-]$/.test(one) ? one : "_")).join("");
}

/** The model server lines `error` quotes after "Last output:", without colour codes or blank lines. */
export function quotedLines(error: string): string[] {
  const at = error.indexOf(LAST_OUTPUT);
  if (at < 0) {
    return [];
  }
  return error
    .slice(at + LAST_OUTPUT.length)
    .split("\n")
    .map((line) => line.replace(COLOUR, "").trim())
    .filter((line) => line !== "");
}

/** Where the error of `name`'s failed load links: its own log when it quotes output, else the Gateway's. */
export function failedLoadTarget(name: string, error: string): LogTarget {
  return error.includes(LAST_OUTPUT) ? { kind: "model", name, quoted: quotedLines(error) } : { kind: "gateway" };
}

/** Where an Apply refused with `status` links: the Gateway's log when it failed (500), else nowhere. */
export function applyTarget(status: number): LogTarget | null {
  return status === 500 ? { kind: "gateway" } : null;
}

/** The link's words (the sketch). */
export function linkWords(target: LogTarget): string {
  return target.kind === "model" ? "Open its log" : "Open the Gateway's log";
}

/**
 * The log `target` opens among `sources`, and the lines to mark: the
 * newest log of that model, else the Gateway's current log; `null` when
 * neither is listed (the screen's default is shown).
 */
export function chooseSource(sources: readonly LogSource[], target: LogTarget): { id: string | null; marked: readonly string[] } {
  if (target.kind === "model") {
    const prefix = `llama-${safeName(target.name)}-`;
    let newest: LogSource | undefined;
    for (const one of sources) {
      const rest = one.label.startsWith(prefix) ? one.label.slice(prefix.length) : "";
      if (one.family === "llama-server" && /^[0-9]+\.log$/.test(rest) && (newest === undefined || one.modified > newest.modified)) {
        newest = one;
      }
    }
    if (newest !== undefined) {
      return { id: newest.id, marked: target.quoted };
    }
  }
  const gateway = sources.find((one) => one.family === "gateway" && one.current) ?? sources.find((one) => one.family === "gateway" && one.label === "gateway.log");
  return { id: gateway?.id ?? null, marked: [] };
}

/**
 * What the red notice of `name`'s failed load with `error` carries in
 * `mode`: the link to its log in a browser, the sketch's words in its
 * place inside Workshop's panel.
 */
export function failedLoadExtra(name: string, error: string, mode: Mode): NoticeExtra {
  if (mode === "panel") {
    return { aside: IN_PANEL };
  }
  const target = failedLoadTarget(name, error);
  return { link: { label: linkWords(target), open: () => openLog(target) } };
}

/**
 * Whether `error`, a request's error, is the failed load of `model`: a
 * load failure's words, `model "<name>": …` (S-1.10, S-10.28).
 */
export function isLoadFailure(error: string, model: string): boolean {
  return error.startsWith(`model "${model}": `);
}

let pending: { readonly target: LogTarget; readonly at: number } | null = null;
const watchers = new Set<() => void>();

/** Goes to `address` in the page. */
function goTo(address: string): void {
  window.location.hash = address;
}

/** Opens the log `target` names: kept for the Logs screen, which is shown. */
export function openLog(target: LogTarget, go: (address: string) => void = goTo, now: () => number = Date.now): void {
  pending = { target, at: now() };
  for (const watcher of watchers) {
    watcher();
  }
  go(LOGS_ADDRESS);
}

/** The target waiting for the Logs screen, taken once; `null` when none, or kept too long. */
export function takeTarget(now: () => number = Date.now): LogTarget | null {
  const taken = pending;
  pending = null;
  return taken !== null && now() - taken.at <= KEEP_MS ? taken.target : null;
}

/** Calls `watcher` at each target opened, until the stop it gives. */
export function watchTarget(watcher: () => void): Stop {
  const own = (): void => watcher();
  watchers.add(own);
  return () => {
    watchers.delete(own);
  };
}
