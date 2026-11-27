// The `/docs` page (E-2.4, decisions 520, 521 and 533): the parts and
// screens marked for it (core/registry.ts), alone, in a browser: the notices,
// which show S-20.3's words when its reads are refused, then the API screen's
// view. No title bar, rail,
// hardware pills or polling. It is never inside Workshop's panel (its
// headers forbid frames, S-3.13), so it always calls the Gateway itself,
// with the sign-in cookie.

import { connect } from "./api.ts";
import { element } from "./frame.ts";
import { type Context, docsParts, docsScreens } from "./registry.ts";

/** Starts the page, then marks it ready. */
export function startDocs(): void {
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }
  document.documentElement.dataset["mode"] = "browser";
  const context: Context = { mode: "browser", onDocs: true };
  // Connected before the parts are mounted, so their first ask goes out.
  connect("browser");
  const page = element("main", "rv-docs");
  root.replaceChildren(page);
  for (const part of docsParts()) {
    const own = element("div", "rv-part");
    page.append(own);
    part.mount(own, context);
  }
  for (const screen of docsScreens()) {
    const own = element("div", "rv-part");
    page.append(own);
    screen.render(own, context, screen.hash);
  }
  document.documentElement.dataset["ready"] = "true";
}
