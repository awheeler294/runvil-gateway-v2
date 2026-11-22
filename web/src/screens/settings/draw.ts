// Draws the Settings screen (decision 281): the side list of the sections
// that signed up and show in this mode, in their order (the design's order:
// System, Gateway, llama.cpp, Workshop, Dominions, Endpoints, Tools, About),
// and the chosen one beside it. `#/settings` alone shows the first section
// (S-20.7 names System for it; until System is built, the first one built).

import { element } from "../../core/frame.ts";
import { type Context, sectionsFor } from "../../core/registry.ts";

import "./settings.css";

/** The address of the section named `key`. */
function address(key: string): string {
  return `#/settings/${key}`;
}

/** Draws the screen at `shown` (`#/settings` or `#/settings/<key>`) into `host`; gives what closes it. */
export function draw(host: HTMLElement, context: Context, shown: string): () => void {
  const sections = sectionsFor(context.mode);
  const chosen = sections.find((section) => address(section.key) === shown) ?? sections[0];
  const nav = element("nav", "rv-settings-nav");
  nav.setAttribute("aria-label", "Settings sections");
  for (const section of sections) {
    const item = element("a", "rv-set-item", section.label);
    item.href = address(section.key);
    if (section === chosen) {
      item.classList.add("rv-active");
      item.setAttribute("aria-current", "page");
    }
    nav.append(item);
  }
  const content = element("div", "rv-settings-content");
  const body = element("div", "rv-settings-body");
  body.append(nav, content);
  host.append(body);
  const left = chosen?.mount(content, context);
  return () => {
    if (typeof left === "function") {
      left();
    }
  };
}
