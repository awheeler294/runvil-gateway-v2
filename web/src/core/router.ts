// The screens' addresses (S-20.7): the URL's hash names the screen, so
// Workshop's `route` (S-20.4) and the browser's back button work. An unknown
// address opens `#/local`. Built from the screens that signed up.

import { type Context, type Screen, screensFor } from "./registry.ts";

/** Where an unknown or empty address goes (S-20.4, S-20.7). */
export const HOME = "#/local";

/** What the router draws into and tells. */
export interface Outlet {
  /** The element a screen is drawn into. */
  readonly host: HTMLElement;
  /** Told the screen shown, or `undefined` when none fits. */
  shown(screen: Screen | undefined): void;
}

/** The screen at `hash` in `context.mode`, else the one at [`HOME`]. */
function find(hash: string, context: Context): { screen: Screen | undefined; hash: string } {
  const screens = screensFor(context.mode);
  const screen = screens.find((known) => known.hash === hash);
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
    const found = find(hash, this.context);
    if (window.location.hash !== found.hash) {
      // Corrects the address without a new history entry or event.
      history.replaceState(history.state, "", found.hash);
    }
    if (this.current === found.hash) {
      return;
    }
    this.current = found.hash;
    this.leave?.();
    this.leave = undefined;
    this.outlet.host.replaceChildren();
    this.outlet.shown(found.screen);
    const left = found.screen?.render(this.outlet.host, this.context);
    this.leave = typeof left === "function" ? left : undefined;
  }
}
