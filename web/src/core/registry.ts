// The page's two registries (PLAN-MVP2.md, "Page side"): each screen and
// each part signs itself up here from its own folder's register.ts, and the
// frame, the rail (in its menu order), the router, the Settings list and the
// `/docs` page are built from what signed up. A part goes into the frame (the title bar, above the screen)
// or is a section of the Settings screen (decision 281), listed in its own
// order. Nothing here touches the page, so the registries can be checked on
// their own.

/** How the page was opened (S-20.2). */
export type Mode = "browser" | "panel";

/** Where a part of the frame goes: the title bar's right side, or above the screen. */
export type FrameSlot = "titlebar.right" | "screen.top";

/** Where a part goes: the frame, or the Settings screen's sections. */
export type Slot = FrameSlot | "settings";

/** What a screen or part is given when it is drawn. */
export interface Context {
  /** How the page was opened. */
  readonly mode: Mode;
  /** Whether it is drawn on the `/docs` page (E-2.4) rather than the Settings page; left out there. */
  readonly onDocs?: boolean;
}

/** A screen's entry in the rail. */
export interface MenuEntry {
  /** The entry's words. */
  readonly label: string;
  /** A plain mark of one or two characters shown beside it. */
  readonly icon: string;
  /**
   * Its place in the rail, smallest first (decisions 479 and 533: Local 10,
   * Remote 20, Profiles 30, Logs 40, API 50, Settings 60).
   */
  readonly order: number;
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
  /**
   * The screens it may be opened from: when the screen shown before it is
   * one of these, "← Back" returns there instead of to `back` (S-20.7,
   * decision 458), and that screen's rail entry is lit.
   */
  readonly backFrom?: readonly string[];
  /** Whether it is also drawn on the `/docs` page (E-2.4, decisions 520 and 533), after the frame's parts marked for it. */
  readonly alsoOnDocs?: boolean;
  /**
   * The names under its address it also shows in `mode`, such as `system`
   * for `#/settings/system` (S-20.7); none when left out.
   */
  subpages?(mode: Mode): readonly string[];
  /**
   * Draws it into `host` for the address shown (its own, or one of its
   * sub-addresses); may return what to do when it is left.
   */
  render(host: HTMLElement, context: Context, address: string): (() => void) | void;
}

/** What every part has. */
interface Placed {
  /** The modes it shows in. */
  readonly modes: readonly Mode[];
  /** Its place among the slot's parts, smallest first (0 when left out). */
  readonly order?: number;
  /** Whether it is also drawn on the `/docs` page (E-2.4, decision 520), which shows only such parts. */
  readonly alsoOnDocs?: boolean;
  /** Draws it into `host`, its own element; may return what to do when it is taken away. */
  mount(host: HTMLElement, context: Context): (() => void) | void;
}

/** A part of the frame, such as a hardware pill. */
export interface FramePart extends Placed {
  /** Where it goes. */
  readonly slot: FrameSlot;
}

/** A section of the Settings screen (decision 281), such as llama.cpp. */
export interface Section extends Placed {
  readonly slot: "settings";
  /** Its name in its address, `#/settings/<key>` (S-20.7). */
  readonly key: string;
  /** Its words in the Settings list. */
  readonly label: string;
}

/** A part: of the frame, or a Settings section. */
export type Part = FramePart | Section;

/** A screen address: `#/` then lower-case words, digits, `-` and `/`. */
const HASH = /^#\/[a-z0-9-]+(\/[a-z0-9-]+)*$/;

/** A section's name in its address. */
const KEY = /^[a-z0-9-]+$/;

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

/** Signs up a part. Two Settings sections with one name are refused. */
export function registerPart(part: Part): void {
  if (part.slot === "settings") {
    const key = part.key;
    if (!KEY.test(key)) {
      throw new Error(`the settings section ${JSON.stringify(key)} is not a plain lower-case name`);
    }
    if (parts.some((known) => known.slot === "settings" && known.key === key)) {
      throw new Error(`the settings section ${key} is signed up twice`);
    }
  }
  parts.push(part);
}

/** The screens that show in `mode`, in the order they signed up. */
export function screensFor(mode: Mode): Screen[] {
  return screens.filter((screen) => screen.modes.includes(mode));
}

/** The screens with a rail entry that show in `mode`, in the rail's order (decision 533). */
export function menuFor(mode: Mode): Screen[] {
  return screensFor(mode)
    .filter((screen) => screen.menu !== undefined)
    .sort((a, b) => (a.menu?.order ?? 0) - (b.menu?.order ?? 0));
}

/** The screens drawn on the `/docs` page (E-2.4, decision 533): those marked for it that show in a browser, in the order they signed up. */
export function docsScreens(): Screen[] {
  return screens.filter((screen) => screen.alsoOnDocs === true && screen.modes.includes("browser"));
}

/** By their order, smallest first. */
function ordered<T extends Placed>(found: T[]): T[] {
  return found.sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
}

/** The parts of the frame for `slot` that show in `mode`, by their order. */
export function partsFor(slot: FrameSlot, mode: Mode): FramePart[] {
  return ordered(
    parts.filter((part): part is FramePart => part.slot === slot && part.modes.includes(mode)),
  );
}

/** The Settings sections that show in `mode`, by their order. */
export function sectionsFor(mode: Mode): Section[] {
  return ordered(parts.filter((part): part is Section => part.slot === "settings" && part.modes.includes(mode)));
}

/**
 * The parts drawn on the `/docs` page (E-2.4, decision 520): those marked
 * for it that show in a browser, the frame's first, then the Settings
 * sections, each by its order.
 */
export function docsParts(): Part[] {
  const marked = parts.filter((part) => part.alsoOnDocs === true && part.modes.includes("browser"));
  return [
    ...ordered(marked.filter((part): part is FramePart => part.slot !== "settings")),
    ...ordered(marked.filter((part): part is Section => part.slot === "settings")),
  ];
}
