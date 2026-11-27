// Draws the Local screen (S-20.9 to S-20.13): the filters above, the list
// on the left (about 38 % of the width) and the selected model's details on
// the right, as the owner's design lays them out. Everything shown comes
// from the Gateway through the shared services; the screen gives back the
// stop the router calls when it is left, which stops every watch and timer.

import { jsonOf, report, send } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import type { Context } from "../../core/registry.ts";
import type { Stop } from "../../core/store.ts";
import { type LibraryRow, library } from "../../services/library.ts";
import { loads, previewBody, readFreed } from "../../services/loads.ts";
import { memory } from "../../services/system.ts";
import { type Local, openLocal } from "./controller.ts";
import { readInfo, revealBody } from "./details.ts";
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

/**
 * What removing `row` would free (S-20.13): for a model with a `repo`,
 * `POST /admin/library/remove-preview`, so a file another model still uses
 * is not promised; for any other, or when the preview fails, its size.
 */
async function frees(row: LibraryRow): Promise<number> {
  const body = previewBody(row.repo);
  if (body === null) {
    return row.sizeBytes;
  }
  return readFreed(jsonOf(await send("POST", "/admin/library/remove-preview", body))) ?? row.sizeBytes;
}

/**
 * `POST /admin/reveal` with `body` (S-20.34, S-19.31); whether the file
 * manager opened. A refusal is shown as its message (S-20.6).
 */
async function reveal(body: string): Promise<boolean> {
  return report(await send("POST", "/admin/reveal", body)) !== undefined;
}

/** Draws the screen into `host` for `context`; gives what closes it. */
export function draw(host: HTMLElement, context: Context): Stop {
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
  // "📁 Model folders" opens the Model folders screen (S-20.41, decision
  // 512 item 4); "＋ Add a model" opens Discover (S-20.7; the owner's
  // answer to question 4). Each one's "← Back" returns here.
  const folders = element("a", "rv-local-folders", "📁 Model folders");
  folders.href = "#/model-folders";
  const add = element("a", "rv-local-add", "＋ Add a model");
  add.href = "#/discover";
  controls.append(folders, add);
  const showDetails = drawDetails(details, (does) => local?.press(does), context.mode);
  local = openLocal(
    {
      library,
      memory,
      loads,
      load: (name) => void loads.load(name),
      unload: (name) => void loads.unload(name),
      remove: (name, title) => void loads.remove(name, title),
      info,
      frees,
      revealBody: (row) => revealBody(row, context.mode),
      reveal,
    },
    (view) => {
      showList(view);
      showDetails(view.details);
    },
  );
  return () => local?.stop();
}
