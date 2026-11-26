// Draws the Remote page (`#/remote`, S-20.14) as the owner's design and
// the approved sketch version 2 (decisions 479 and 480) lay it out:
// "＋ Add a model" (opening the providers list, S-20.7) and the kind
// filters with their counts above, the list on the left (about 38 %, the
// connections as heading rows with their models under them) and the
// chosen model's or connection's panel on the right. Everything comes from
// the Gateway through the shared services (each asked every 5 seconds
// while showing and at once after an Apply or a Revert, decision 454); the
// screen gives back the stop the router calls when it is left.

import { element } from "../../core/frame.ts";
import { notify } from "../../core/notices.ts";
import type { Stop } from "../../core/store.ts";
import { stagedConnections } from "../../services/changes.ts";
import { endpoints } from "../../services/endpoints.ts";
import { online } from "../../services/online.ts";
import { type Remote, type RemoteView, openRemote } from "./controller.ts";
import { drawList } from "./draw-list.ts";
import { drawPanel } from "./draw-panel.ts";

import "./remote.css";

/** Draws the controls into `host`; gives what shows a view's chips. */
function controls(host: HTMLElement, act: () => Remote | undefined): (view: RemoteView) => void {
  const top = element("div", "rv-remote-top");
  // "＋ Add a model" opens the providers list (S-20.7); its "← Back" returns here.
  const add = element("a", "rv-remote-add", "＋ Add a model");
  add.href = "#/providers";
  top.append(add);
  const chips = element("div", "rv-remote-chips");
  chips.setAttribute("role", "group");
  chips.setAttribute("aria-label", "Kinds");
  host.append(top, chips);
  let drawn = "";
  return (view) => {
    const text = JSON.stringify(view.chips);
    if (text === drawn) {
      return;
    }
    drawn = text;
    chips.replaceChildren(
      ...view.chips.map((chip) => {
        const button = element("button", chip.on ? "rv-remote-chip rv-on" : "rv-remote-chip", `${chip.label} ${chip.count}`);
        button.type = "button";
        button.setAttribute("aria-pressed", String(chip.on));
        button.addEventListener("click", () => act()?.filter(chip.kind));
        return button;
      }),
    );
  };
}

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const top = element("div", "rv-remote-controls");
  const list = element("div", "rv-remote-list");
  list.setAttribute("aria-label", "Connections and their models");
  const details = element("div", "rv-remote-details");
  const split = element("div", "rv-remote-split");
  split.append(list, details);
  host.append(top, split);

  let screen: Remote | undefined;
  const showControls = controls(top, () => screen);
  const showList = drawList(list, {
    chooseModel: (connection, name) => screen?.chooseModel(connection, name),
    chooseConnection: (id) => screen?.chooseConnection(id),
  });
  const showPanel = drawPanel(details, {
    askRemove: () => screen?.askRemove(),
    cancelRemove: () => screen?.cancelRemove(),
    remove: () => void screen?.remove(),
  });
  const sources = {
    online,
    endpoints,
    staged: stagedConnections,
    remove: (id: string) => endpoints.remove(id),
    notify: (text: string) => notify("error", text),
  };
  screen = openRemote(sources, (view) => {
    showControls(view);
    showList(view);
    showPanel(view.panel);
  });
  return () => screen?.stop();
}
