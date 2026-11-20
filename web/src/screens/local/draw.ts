// Draws the Local screen: the list on the left (about 38 % of the width) and
// the details on the right, as the owner's design lays them out. The list
// is empty until it is built (sprint 5): the page shows no sample models.

import { element } from "../../core/frame.ts";

import "./local.css";

/** Draws the screen into `host`. */
export function draw(host: HTMLElement): void {
  const list = element("div", "rv-local-list");
  list.setAttribute("aria-label", "Models on this computer");
  const head = element("div", "rv-local-head");
  head.append(element("span", "rv-local-tab", "Local"));
  const empty = element("p", "rv-local-empty", "The model list is not built yet.");
  list.append(head, element("ul", "rv-local-rows"), empty);
  const details = element("div", "rv-local-details");
  const split = element("div", "rv-local-split");
  split.append(list, details);
  host.append(split);
}
