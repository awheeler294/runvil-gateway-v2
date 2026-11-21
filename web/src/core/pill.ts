// A read-only pill in the title bar, as the owner's design draws them
// (S-20.8): a plain mark, a value in bold, then its unit. Shared by the
// hardware pills; it names none of them.

import { element } from "./frame.ts";
import { systemAnswers } from "./hardware.ts";

/** What a pill shows besides its value. */
export interface PillLook {
  /** A plain one-character mark (no vendor logos). */
  readonly icon: string;
  /** The words after the value, such as `RAM`. */
  readonly unit: string;
  /** What it is, for the hover text and screen readers. */
  readonly label: string;
}

/** Shown until the first answer. */
export const NOT_YET = "…";

/** Draws a pill into `host`; sets its value with the function it returns. */
export function pill(host: HTMLElement, look: PillLook): (value: string) => void {
  const shown = element("div", "rv-pill");
  shown.title = look.label;
  const icon = element("span", "rv-pill-icon", look.icon);
  icon.setAttribute("aria-hidden", "true");
  const value = element("b", "rv-pill-value", NOT_YET);
  shown.append(icon, value, element("span", "rv-pill-unit", look.unit));
  host.append(shown);
  return (text) => {
    value.textContent = text;
  };
}

/**
 * A hardware pill (S-20.8) in `host`: it shows what `read` makes of each
 * `GET /admin/system` answer (S-12.10), from the one source the pills and
 * the fit badge share (hardware.ts: at once, every 15 seconds while
 * showing, and again after a load or unload); when `read` gives
 * `undefined` (the answer leaves the value out), the last value stays.
 */
export function hardwarePill(host: HTMLElement, look: PillLook, read: (system: unknown) => string | undefined): void {
  const set = pill(host, look);
  // A part of the frame stays for the page's life, so its watch is never stopped.
  systemAnswers.watch((system) => {
    const text = system === undefined ? undefined : read(system);
    if (text !== undefined) {
      set(text);
    }
  });
}

/** Bytes in a GiB. */
const GIB = 1024 ** 3;

/** `bytes` as `<n> GiB`: one decimal below 100, whole numbers above. */
export function gib(bytes: number): string {
  const value = bytes / GIB;
  return `${value < 100 ? value.toFixed(1) : Math.round(value).toString()} GiB`;
}

/**
 * The field `key` of `value`, if `value` is an object. `T` is the answer's
 * type (`web/src/types/api.ts`, made from `docs/openapi.json`), so `tsc`
 * refuses a field the Gateway does not send; the value is still read with
 * care, as S-20.6 says.
 */
export function field<T extends object>(value: unknown, key: keyof T & string): unknown {
  if (value === null || typeof value !== "object" || Array.isArray(value)) {
    return undefined;
  }
  return (value as Record<string, unknown>)[key];
}

/** `value` when it is a number that is not negative, else `undefined`. */
export function amount(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
}
