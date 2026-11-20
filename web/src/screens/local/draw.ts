// Draws the Local screen (S-20.9 to S-20.11): the filters above, the list
// on the left (about 38 % of the width) and the selected model's details on
// the right, as the owner's design lays them out. Everything shown comes
// from the Gateway through the shared services; the screen gives back the
// stop the router calls when it is left, which stops every watch and timer.

import { jsonOf, send } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import type { Stop } from "../../core/store.ts";
import { library } from "../../services/library.ts";
import { loads } from "../../services/loads.ts";
import { memory } from "../../services/system.ts";
import { type Local, openLocal } from "./controller.ts";
import { readInfo } from "./details.ts";
import { drawDetails } from "./draw-details.ts";
import { drawList } from "./draw-list.ts";

import "./local.css";

/**
 * `GET /admin/model-info?model=<name>` (S-9.17), read. Its failure leaves
 * the tags out and changes nothing else, so it shows no notice (S-20.10).
 */
async function info(name: string): Promise<ReturnType<typeof readInfo>> {
  return readInfo(jsonOf(await send("GET", `/admin/model-info?model=${encodeURIComponent(name)}`, null)));
}

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const controls = element("div", "rv-local-controls");
  const list = element("div", "rv-local-list");
  list.setAttribute("aria-label", "Models on this computer");
  const details = element("div", "rv-local-details");
  const split = element("div", "rv-local-split");
  split.append(list, details);
  host.append(controls, split);

  let local: Local | undefined;
  const showList = drawList(controls, list, {
    filter: (filter) => local?.filter(filter),
    choose: (name) => local?.choose(name),
  });
  // "＋ Add a model" opens Discover (S-20.7; the owner's answer to question 4).
  const add = element("a", "rv-local-add", "＋ Add a model");
  add.href = "#/discover";
  controls.append(add);
  const showDetails = drawDetails(details, (does) => local?.press(does));
  local = openLocal(
    {
      library,
      memory,
      loads,
      load: (name) => void loads.load(name),
      unload: (name) => void loads.unload(name),
      info,
    },
    (view) => {
      showList(view);
      showDetails(view.details);
    },
  );
  return () => local?.stop();
}
