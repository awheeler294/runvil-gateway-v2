// The screens' addresses (S-20.7): the URL's hash names the screen, so
// Workshop's `route` (S-20.4) and the browser's back button work. A screen
// may also answer names under its address (`#/settings/<section>`). An
// unknown address opens `#/local`. Built from the screens that signed up.

import { type Context, type Mode, type Screen, screensFor } from "./registry.ts";

/** Where an unknown or empty address goes (S-20.4, S-20.7). */
export const HOME = "#/local";

/** What the router draws into and tells. */
export interface Outlet {
  /** The element a screen is drawn into. */
  readonly host: HTMLElement;
  /**
   * Told the screen shown, or `undefined` when none fits, and the address
   * its "← Back" returns to (none for a screen without one).
   */
  shown(screen: Screen | undefined, back: string | undefined): void;
}

/**
 * Where "← Back" on `screen` returns to (S-20.7, decision 458): the screen
 * shown before it (`previous`) when it is one `screen` may be opened from,
 * else its own `back`.
 */
export function backFor(screen: Pick<Screen, "back" | "backFrom"> | undefined, previous: string | undefined): string | undefined {
  if (screen?.back === undefined) {
    return undefined;
  }
  return previous !== undefined && (screen.backFrom ?? []).includes(previous) ? previous : screen.back;
}

/** The rail entry (of `entries`' addresses) of the screen at `address`: its own, or the one it is a sub-address of. */
export function litEntry(entries: readonly string[], address: string | undefined): string | undefined {
  if (address === undefined) {
    return undefined;
  }
  return entries.find((entry) => address === entry || address.startsWith(`${entry}/`));
}

/** Whether `screen` answers `hash` in `mode`: its own address, or one of its sub-addresses. */
function answers(screen: Screen, hash: string, mode: Mode): boolean {
  if (screen.hash === hash) {
    return true;
  }
  const prefix = `${screen.hash}/`;
  return hash.startsWith(prefix) && (screen.subpages?.(mode) ?? []).includes(hash.slice(prefix.length));
}

/** The screen at `hash` in `mode`, with the address shown; else the one at [`HOME`]. */
export function findScreen(hash: string, mode: Mode): { screen: Screen | undefined; hash: string } {
  const screens = screensFor(mode);
  const screen = screens.find((known) => answers(known, hash, mode));
  if (screen !== undefined) {
    return { screen, hash };
  }
  return { screen: screens.find((known) => known.hash === HOME), hash: HOME };
}

/** The hash router. */
export class Router {
  private leave: (() => void) | undefined;
  private current: string | undefined;
  // Plain fields, not constructor parameter properties: the Node tests'
  // type check reaches this file and accepts only erasable syntax.
  private readonly context: Context;
  private readonly outlet: Outlet;

  constructor(context: Context, outlet: Outlet) {
    this.context = context;
    this.outlet = outlet;
    window.addEventListener("hashchange", () => this.show(window.location.hash));
  }

  /** Shows the screen at `hash` (Workshop's `route`, or the address now). */
  show(hash: string): void {
    const found = findScreen(hash, this.context.mode);
    if (window.location.hash !== found.hash) {
      // Corrects the address without a new history entry or event.
      history.replaceState(history.state, "", found.hash);
    }
    if (this.current === found.hash) {
      return;
    }
    const previous = this.current;
    this.current = found.hash;
    this.leave?.();
    this.leave = undefined;
    this.outlet.host.replaceChildren();
    this.outlet.shown(found.screen, backFor(found.screen, previous));
    const left = found.screen?.render(this.outlet.host, this.context, found.hash);
    this.leave = typeof left === "function" ? left : undefined;
  }
}
