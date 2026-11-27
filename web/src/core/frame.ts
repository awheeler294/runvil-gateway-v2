// The frame (S-20.7): the title bar (the Runvil icon, "Runvil Gateway", the
// screen's name and the title bar's parts), the rail that can be widened,
// with an entry for each screen that has one, the parts above the screen,
// and the screen. Built from the registries; it names no screen or part.

import { type Context, type FrameSlot, type Screen, menuFor, partsFor } from "./registry.ts";
import { type Outlet, litEntry } from "./router.ts";

/** The product's name in the title bar (S-20.7). */
export const PRODUCT = "Runvil Gateway";

/** A new element with a class and, if given, its text. */
export function element<K extends keyof HTMLElementTagNameMap>(
  tag: K,
  className: string,
  text?: string,
): HTMLElementTagNameMap[K] {
  const made = document.createElement(tag);
  made.className = className;
  if (text !== undefined) {
    made.textContent = text;
  }
  return made;
}

/** The frame's places the router and the parts use. */
export interface Frame extends Outlet {
  /** The element of `slot`. */
  slot(slot: FrameSlot): HTMLElement;
}

/** The title bar: icon, product name, "← Back" and the screen name, then its parts. */
function titleBar(back: HTMLElement, screenName: HTMLElement, right: HTMLElement): HTMLElement {
  const bar = element("header", "rv-titlebar");
  const mark = element("img", "rv-mark");
  mark.src = "icons/runvil-icon.png";
  mark.srcset = "icons/runvil-icon.png 1x, icons/runvil-icon@2x.png 2x";
  mark.alt = "";
  mark.width = 32;
  mark.height = 32;
  const section = element("div", "rv-section");
  section.append(back, screenName);
  bar.append(mark, element("span", "rv-product", PRODUCT), section, right);
  return bar;
}

/** The rail: its toggle, then one entry per screen with a menu entry, in the menu's order. */
function rail(screens: readonly Screen[]): { nav: HTMLElement; entries: Map<string, HTMLAnchorElement> } {
  const nav = element("nav", "rv-rail rv-collapsed");
  nav.setAttribute("aria-label", "Screens");
  const toggle = element("button", "rv-rail-toggle", "›");
  toggle.type = "button";
  const widen = (wide: boolean): void => {
    nav.classList.toggle("rv-collapsed", !wide);
    toggle.textContent = wide ? "‹" : "›";
    toggle.title = wide ? "Narrow the menu" : "Widen the menu";
    toggle.setAttribute("aria-expanded", String(wide));
  };
  widen(false);
  toggle.addEventListener("click", () => widen(nav.classList.contains("rv-collapsed")));
  nav.append(toggle);
  const entries = new Map<string, HTMLAnchorElement>();
  for (const screen of screens) {
    if (screen.menu === undefined) {
      continue;
    }
    const entry = element("a", "rv-rail-item");
    entry.href = screen.hash;
    entry.title = screen.menu.label;
    const icon = element("span", "rv-rail-icon", screen.menu.icon);
    icon.setAttribute("aria-hidden", "true");
    entry.append(icon, element("span", "rv-rail-label", screen.menu.label));
    nav.append(entry);
    entries.set(screen.hash, entry);
  }
  return { nav, entries };
}

/** Mounts every part of `slot` for `context` into `host`, each in its own element. */
function mountParts(slot: FrameSlot, host: HTMLElement, context: Context): void {
  for (const part of partsFor(slot, context.mode)) {
    const own = element("div", "rv-part");
    host.append(own);
    part.mount(own, context);
  }
}

/** Builds the frame into `root` for `context`. */
export function buildFrame(root: HTMLElement, context: Context): Frame {
  const screenName = element("h1", "rv-screen-name");
  const back = element("a", "rv-back", "← Back");
  back.hidden = true;
  const slots: Record<FrameSlot, HTMLElement> = {
    "titlebar.right": element("div", "rv-slot rv-titlebar-right"),
    "screen.top": element("div", "rv-slot rv-screen-top"),
  };
  const { nav, entries } = rail(menuFor(context.mode));
  const host = element("section", "rv-screen");
  const content = element("main", "rv-content");
  content.append(slots["screen.top"], host);
  const body = element("div", "rv-body");
  body.append(nav, content);
  const frame = element("div", "rv-frame");
  frame.append(titleBar(back, screenName, slots["titlebar.right"]), body);
  root.replaceChildren(frame);
  for (const slot of Object.keys(slots) as FrameSlot[]) {
    mountParts(slot, slots[slot], context);
  }
  return {
    host,
    slot: (slot) => slots[slot],
    shown(screen, backTo) {
      screenName.textContent = screen?.title ?? "";
      back.hidden = backTo === undefined;
      back.href = backTo ?? "";
      const lit = litEntry([...entries.keys()], screen?.menu === undefined ? backTo : screen.hash);
      for (const [hash, entry] of entries) {
        const active = lit === hash;
        entry.classList.toggle("rv-active", active);
        if (active) {
          entry.setAttribute("aria-current", "page");
        } else {
          entry.removeAttribute("aria-current");
        }
      }
    },
  };
}
