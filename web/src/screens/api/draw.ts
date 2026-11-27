// Draws the API screen (E-2.4, decisions 512 and 533): in a browser the
// view of draw-view.ts, inside Workshop's panel only the one line. The same
// code draws the `/docs` page, without the screen's margins.

import { call, inBrowserOnly } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import type { Context } from "../../core/registry.ts";
import type { Stop } from "../../core/store.ts";
import { type ApiDeps, type ApiView, openApi } from "./controller.ts";
import { browserView } from "./draw-view.ts";

import "./api.css";

/** The page's own calls: the description, in a browser only (C-8.4), and the settings schema. */
const PAGE: ApiDeps = {
  describe: () => inBrowserOnly("/openapi.json"),
  schema: () => call("GET", "/admin/schema"),
};

type Shown = Extract<ApiView, { kind: "shown" }>;

/** Draws the screen into `host`, at `#/api` or as the `/docs` page; gives what closes it. */
export function draw(host: HTMLElement, context: Context): Stop {
  const onDocs = context.onDocs === true;
  const own = onDocs ? host : element("div", "rv-api-screen");
  if (!onDocs) {
    host.append(own);
  }
  let update: ((view: Shown) => void) | undefined;
  const screen = openApi(
    context.mode,
    PAGE,
    (view) => {
      if (view.kind === "panel") {
        own.replaceChildren(element("div", "rv-api-panel-only", view.line));
      } else if (view.kind === "shown") {
        update ??= browserView(own, (press) => screen.press(press), view.newTab);
        update(view);
      } else {
        own.replaceChildren();
        update = undefined;
      }
    },
    onDocs ? "docs" : "screen",
  );
  return () => screen.stop();
}
