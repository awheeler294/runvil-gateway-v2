// Draws Add a model, Remote (`#/providers`, S-20.19), as the owner's design
// and the approved sketch (sketches/remote-page.html, parts 1 to 3) lay it
// out: "Sheet generated …" and Refresh, the kind chips with their counts,
// the providers on the left and the chosen one's panel on the right; or,
// in their place, "Loading the cloud model sheet…" or the Gateway's
// message with Refresh. Everything comes from the Gateway (the sheet and
// the connections, through the shared services) and is set as text; the
// screen gives back the stop the router calls when it is left.

import { element } from "../../core/frame.ts";
import { notify } from "../../core/notices.ts";
import type { Stop } from "../../core/store.ts";
import { readStagedConnections, stagedConnections } from "../../services/changes.ts";
import { endpoints } from "../../services/endpoints.ts";
import { sheet } from "../../services/sheet.ts";
import { type Providers, type ProvidersView, openProviders } from "./controller.ts";
import { drawList } from "./draw-list.ts";
import { drawPanel } from "./draw-panel.ts";

import "./providers.css";

/** A Refresh button. */
function refreshButton(className: string, act: () => Providers | undefined): HTMLButtonElement {
  const button = element("button", className);
  button.type = "button";
  button.addEventListener("click", () => act()?.refresh());
  return button;
}

/** Draws the controls into `host`; gives what shows a view's. */
function controls(host: HTMLElement, act: () => Providers | undefined): (view: ProvidersView) => void {
  const top = element("div", "rv-prov-top");
  const generated = element("span", "rv-prov-generated");
  const refresh = refreshButton("rv-prov-refresh", act);
  top.append(generated, refresh);
  const chips = element("div", "rv-prov-chips");
  chips.setAttribute("role", "group");
  chips.setAttribute("aria-label", "Kinds");
  host.append(top, chips);
  let drawn = "";
  return (view) => {
    generated.textContent = view.generated ?? "";
    refresh.textContent = view.refresh.label;
    refresh.disabled = !view.refresh.enabled;
    chips.hidden = view.chips.length === 0;
    const text = JSON.stringify(view.chips);
    if (text === drawn) {
      return;
    }
    drawn = text;
    chips.replaceChildren(
      ...view.chips.map((chip) => {
        const button = element("button", chip.on ? "rv-prov-chip rv-on" : "rv-prov-chip", `${chip.label} ${chip.count}`);
        button.type = "button";
        button.setAttribute("aria-pressed", String(chip.on));
        button.addEventListener("click", () => act()?.bucket(chip.kind));
        return button;
      }),
    );
  };
}

/** Draws the sheet's states into `host` (loading, or no sheet with Refresh); gives what shows a view's. */
function sheetState(host: HTMLElement, act: () => Providers | undefined): (view: ProvidersView) => void {
  const spinner = element("span", "rv-prov-spin");
  spinner.setAttribute("aria-hidden", "true");
  const words = element("b", "rv-prov-state-text");
  const again = refreshButton("rv-prov-refresh rv-prov-again", act);
  host.setAttribute("role", "status");
  host.append(spinner, words, again);
  return (view) => {
    host.hidden = view.note === null && view.message === null;
    spinner.hidden = view.note === null;
    words.textContent = view.note ?? view.message ?? "";
    again.hidden = view.message === null;
    again.textContent = view.refresh.label;
    again.disabled = !view.refresh.enabled;
  };
}

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const top = element("div", "rv-prov-controls");
  const state = element("div", "rv-prov-state");
  const list = element("div", "rv-prov-list");
  list.setAttribute("aria-label", "Providers");
  const details = element("div", "rv-prov-details");
  const split = element("div", "rv-prov-split");
  split.append(list, details);
  host.append(top, state, split);

  let screen: Providers | undefined;
  const showControls = controls(top, () => screen);
  const showState = sheetState(state, () => screen);
  const showList = drawList(list, (name) => screen?.choose(name));
  const showPanel = drawPanel(details, {
    kind: (kind) => screen?.kind(kind),
    family: (family) => screen?.family(family),
    tick: (id, on) => screen?.tick(id, on),
    snapshots: (id) => screen?.snapshots(id),
    add: () => void screen?.add(),
    connect: (key) => screen?.connect(key) ?? Promise.resolve("clear"),
    cancel: () => screen?.cancel(),
    askRemove: () => screen?.askRemove(),
    cancelRemove: () => screen?.cancelRemove(),
    remove: () => void screen?.remove(),
  });
  const sources = {
    sheet,
    endpoints,
    staged: stagedConnections,
    readStaged: readStagedConnections,
    refresh: () => void sheet.refresh(),
    connect: (id: string, body: object) => endpoints.connect(id, body),
    remove: (id: string) => endpoints.remove(id),
    notify: (text: string) => notify("error", text),
  };
  screen = openProviders(sources, (view) => {
    showControls(view);
    showState(view);
    split.hidden = view.phase !== "ready";
    showList(view);
    showPanel(view.panel);
  });
  return () => screen?.stop();
}
