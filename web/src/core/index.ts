// The page's core (PLAN-MVP2.md, "Page side"): it reads how the page was
// opened (S-20.2), builds the frame from the screens and parts that signed
// up, starts the hash router and connects the calls: in a browser to the
// page's own address, in Workshop's panel through the bridge (S-20.4).

import "./core.css";

import { connect } from "./api.ts";
import { Bridge } from "./bridge.ts";
import { buildFrame } from "./frame.ts";
import { opened } from "./mode.ts";
import { setWaiting } from "./notices.ts";
import { Router } from "./router.ts";

/** S-20.4's note for a panel without a good bridge. */
export const WAITING = "Waiting for Workshop: the Gateway's data isn't available here.";

/** Starts the page, then marks it ready. */
export function start(): void {
  const how = opened(window.location.search);
  const root = document.getElementById("app");
  if (root === null) {
    return;
  }
  document.documentElement.dataset["mode"] = how.mode;
  const context = { mode: how.mode };
  let router: Router | undefined;
  // Connected before the parts are mounted, so their first ask goes out.
  if (how.mode === "browser") {
    connect("browser");
  } else if (how.bridge === null || window.parent === window) {
    // Inert (S-20.4): the frame and its note, and no call or request. A
    // page opened on its own has no Workshop around it to answer.
    setWaiting(WAITING);
  } else {
    const panel = new Bridge(how.bridge, (route) => router?.show(route));
    connect(
      "panel",
      (method, path, body) => panel.call(method, path, body),
      (action) => panel.action(action),
    );
    // Workshop's answers arrive as later events, once the router exists.
    panel.start();
  }
  const frame = buildFrame(root, context);
  router = new Router(context, frame);
  router.show(window.location.hash);
  document.documentElement.dataset["ready"] = "true";
}
