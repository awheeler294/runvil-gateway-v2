// Draws the Remote page's panel (S-20.14, S-20.26; the approved sketch
// version 2): for a model, its mark, name, "<connection> · key set", the
// tags (context, "Vision", kind), "API" and its provider's name for it;
// for a connection, its mark, name and kind, address, key chip and hint,
// and its models ("<name> ← <provider's name>", or "No models."). The
// design's "Use model" button is left out (S-20.14); "＋ Add API key"
// waits for Secrets (feature 35). A connection's panel has Remove, which
// asks first in the panel ("Remove <id>? …" with Remove and Cancel), then
// stages (S-20.20, S-20.26). It is drawn again only when it changed.
// Everything from the Gateway is set as text (S-20.29).

import { element } from "../../core/frame.ts";
import { markElement } from "../../core/mark.ts";
import { PANEL_SIZE } from "../../core/logos.ts";
import { keyElement } from "./draw-list.ts";
import type { PanelView } from "./view.ts";

/** What the connection panel's buttons do. */
export interface PanelActions {
  askRemove(): void;
  cancelRemove(): void;
  remove(): void;
}

/** A button with `words`. */
function button(className: string, words: string, act: () => void): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.addEventListener("click", act);
  return made;
}

/** The head: the mark, the title and the line under it. */
function head(view: NonNullable<PanelView>, title: HTMLElement, sub: HTMLElement): HTMLElement {
  const box = element("div", "rv-remote-dhead");
  const main = element("div", "rv-remote-dmain");
  main.append(title, sub);
  box.append(markElement(view.mark, "rv-prov-dlogo", PANEL_SIZE), main);
  return box;
}

/** A model's panel. */
function modelPanel(view: Extract<PanelView, { kind: "model" }>): HTMLElement[] {
  const tags = element("div", "rv-remote-tags");
  tags.append(...view.tags.map((tag) => element("span", tag.vision ? "rv-remote-tag rv-vision" : "rv-remote-tag", tag.label)));
  const specs = element("div", "rv-remote-specs");
  specs.append(element("span", "rv-remote-api", "API"));
  const upstream = element("div", "rv-remote-upbox");
  upstream.append(element("span", "rv-remote-upstream", view.upstream));
  return [head(view, element("h2", "rv-remote-dtitle", view.name), element("div", "rv-remote-dsub", view.sub)), tags, specs, upstream];
}

/** A connection's panel. */
function connectionPanel(view: Extract<PanelView, { kind: "connection" }>, actions: PanelActions): HTMLElement[] {
  const title = element("h2", "rv-remote-dtitle rv-remote-mono", view.id);
  const name = element("div", "rv-remote-dname");
  name.append(title, element("span", "rv-remote-proto", view.protocol));
  const key = element("div", "rv-remote-tags");
  key.append(keyElement(view.key));
  if (view.hint !== null) {
    key.append(element("span", "rv-remote-hint", view.hint));
  }
  const models = element("div", "rv-remote-epmodels");
  if (view.models.length === 0) {
    models.append(element("span", "rv-remote-nomodels", "No models."));
  } else {
    models.append(
      ...view.models.map((model) => {
        const line = element("div", "rv-remote-epmodel");
        line.append(element("span", "rv-remote-mono", model.name), element("span", "rv-remote-epup", `← ${model.upstream}`));
        return line;
      }),
    );
  }
  const acting = element("div", "rv-remote-acting");
  if (view.remove) {
    const remove = button("rv-remote-remove", "Remove", () => actions.askRemove());
    remove.disabled = view.busy;
    acting.append(remove);
  }
  if (view.remove && view.question !== null) {
    const confirm = element("div", "rv-remote-confirm");
    const buttons = element("div", "rv-remote-confirm-actions");
    buttons.append(button("rv-remote-confirm-remove", "Remove", () => actions.remove()), button("rv-remote-cancel", "Cancel", () => actions.cancelRemove()));
    confirm.append(element("p", "rv-remote-question", view.question), buttons);
    acting.append(confirm);
  }
  const shown = acting.childElementCount > 0 ? [acting] : [];
  return [head(view, name, element("div", "rv-remote-durl", view.baseUrl)), key, ...shown, models];
}

/** Draws the panel into `host`; gives what shows a panel (`null`: none). */
export function drawPanel(host: HTMLElement, actions: PanelActions): (view: PanelView) => void {
  let drawn: string | undefined;
  return (view) => {
    const text = JSON.stringify(view);
    if (text === drawn) {
      return;
    }
    drawn = text;
    if (view === null) {
      host.replaceChildren();
    } else {
      host.replaceChildren(...(view.kind === "model" ? modelPanel(view) : connectionPanel(view, actions)));
    }
  };
}
