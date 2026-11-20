// The page's two registries (PLAN-MVP2.md, "Page side"): each screen and
// each part of the frame signs itself up here from its own folder's
// register.ts, and the frame, the rail and the router are built from what
// signed up. Nothing here touches the page, so the registries can be
// checked on their own.

/** How the page was opened (S-20.2). */
export type Mode = "browser" | "panel";

/** Where a part goes: the title bar's right side, or above the screen. */
export type Slot = "titlebar.right" | "screen.top";

/** What a screen or part is given when it is drawn. */
export interface Context {
  /** How the page was opened. */
  readonly mode: Mode;
}

/** A screen's entry in the rail. */
export interface MenuEntry {
  /** The entry's words. */
  readonly label: string;
  /** A plain one-character mark shown beside it. */
  readonly icon: string;
}

/** A screen, at its address (S-20.7). */
export interface Screen {
  /** Its address, such as `#/local`. */
  readonly hash: string;
  /** Its name in the title bar. */
  readonly title: string;
  /** Its rail entry, if it has one. */
  readonly menu?: MenuEntry;
  /** The modes it shows in. */
  readonly modes: readonly Mode[];
  /**
   * The address "← Back" in the title bar returns to (S-20.7), for a screen
   * opened from another; while it shows, that screen's rail entry is lit.
   */
  readonly back?: string;
  /** Draws it into `host`; may return what to do when it is left. */
  render(host: HTMLElement, context: Context): (() => void) | void;
}

/** A part of the frame, such as a hardware pill. */
export interface Part {
  /** Where it goes. */
  readonly slot: Slot;
  /** The modes it shows in. */
  readonly modes: readonly Mode[];
  /** Its place among the slot's parts, smallest first (0 when left out). */
  readonly order?: number;
  /** Draws it into `host`, its own element in the slot. */
  mount(host: HTMLElement, context: Context): void;
}

/** A screen address: `#/` then lower-case words, digits, `-` and `/`. */
const HASH = /^#\/[a-z0-9-]+(\/[a-z0-9-]+)*$/;

const screens: Screen[] = [];
const parts: Part[] = [];

/** Signs up a screen. Two screens with one address are refused. */
export function registerScreen(screen: Screen): void {
  if (!HASH.test(screen.hash)) {
    throw new Error(`the screen address ${JSON.stringify(screen.hash)} is not of the form #/name`);
  }
  if (screens.some((known) => known.hash === screen.hash)) {
    throw new Error(`the screen address ${screen.hash} is signed up twice`);
  }
  screens.push(screen);
}

/** Signs up a part of the frame. */
export function registerPart(part: Part): void {
  parts.push(part);
}

/** The screens that show in `mode`, in the order they signed up. */
export function screensFor(mode: Mode): Screen[] {
  return screens.filter((screen) => screen.modes.includes(mode));
}

/** The parts for `slot` that show in `mode`, by their order. */
export function partsFor(slot: Slot, mode: Mode): Part[] {
  return parts
    .filter((part) => part.slot === slot && part.modes.includes(mode))
    .sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
}
