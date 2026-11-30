// Draws the Profiles screen (`#/profiles`, S-20.22, decision 538) as the
// owner's approved sketch sketches/profiles.html draws it: the heading
// once with its note right under it (old bug runvil-gateway#27), "＋ New
// profile", the New / Edit panel above the cards (draw-panel.ts), and a
// card per profile with its badges, Activate, Edit, hint and models (no
// count, #28), each tagged "local" or "speech" (decision 626). Everything comes from the Gateway through the profiles
// store (asked every 5 seconds while showing, and at once after a change),
// in a browser and in Workshop's panel alike; every name is set as text.
// The cards are drawn afresh only when they changed, so a click is never
// lost to a redraw. It gives back the stop the router calls when it is left.

import { element } from "../../core/frame.ts";
import { clearRestart, notify, setRestart } from "../../core/notices.ts";
import type { Stop } from "../../core/store.ts";
import { changes } from "../../services/changes.ts";
import { profiles, switchProfile } from "../../services/profiles.ts";
import { settings } from "../../services/stage-settings.ts";
import { type Profiles, type ProfilesView, openProfiles } from "./controller.ts";
import { type Panel, makePanel } from "./draw-panel.ts";
import { PROFILE_LIST, profileChange } from "./edits.ts";
import { type CardView, NOTE } from "./view.ts";

import "./profiles.css";

/** One card. */
function cardLine(card: CardView, busy: boolean, act: () => Profiles | undefined): HTMLElement {
  const classes = ["rv-profiles-card"];
  if (card.active) {
    classes.push("rv-active");
  }
  if (card.waiting !== null) {
    classes.push("rv-waiting");
  }
  if (card.kind === "removed") {
    classes.push("rv-removed");
  }
  const box = element("div", classes.join(" "));
  box.dataset["profile"] = card.name;
  const head = element("div", "rv-profiles-head");
  const name = element("div", "rv-profiles-name");
  name.append(element("span", "rv-profiles-nm", card.name));
  if (card.active) {
    name.append(element("span", "rv-profiles-active", "Active"));
  }
  if (card.next) {
    name.append(element("span", "rv-profiles-next", "Starts next time"));
  }
  if (card.waiting !== null) {
    name.append(element("span", "rv-profiles-wait", card.waiting));
  }
  if (card.was !== null) {
    name.append(element("span", "rv-profiles-was", `was ${card.was}`));
  }
  const actions = element("div", "rv-profiles-actions");
  if (card.activate !== null) {
    const activate = element("button", "rv-profiles-activate", "Activate");
    activate.type = "button";
    activate.disabled = busy || card.activate === "greyed";
    activate.addEventListener("click", () => void act()?.activate(card.target));
    actions.append(activate);
  }
  if (card.edit) {
    const edit = element("button", "rv-profiles-btn rv-profiles-edit", "Edit");
    edit.type = "button";
    edit.disabled = busy;
    edit.addEventListener("click", () => act()?.edit(card.name));
    actions.append(edit);
  }
  head.append(name, actions);
  box.append(head);
  if (card.hint !== null) {
    box.append(element("div", "rv-profiles-hint", card.hint));
  }
  if (card.noModels !== null) {
    box.append(element("div", "rv-profiles-nomodels", card.noModels));
  } else {
    const models = element("div", "rv-profiles-models");
    models.append(
      ...card.models.map((model) => {
        const chip = element("span", "rv-profiles-pm");
        chip.append(element("span", "rv-profiles-pm-logo", model.name.slice(0, 2)), element("span", "rv-profiles-pm-name", model.name));
        if (model.tag !== null) {
          chip.append(element("span", "rv-profiles-pm-tag", model.tag));
        }
        return chip;
      }),
    );
    box.append(models);
  }
  return box;
}

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const screen = element("div", "rv-profiles-screen");
  const top = element("div", "rv-profiles-top");
  const add = element("button", "rv-profiles-new", "＋ New profile");
  add.type = "button";
  top.append(element("h1", "rv-profiles-title", "Profiles"), add);
  const panelHost = element("div", "rv-profiles-panel-host");
  const list = element("div", "rv-profiles-list");
  screen.append(top, element("p", "rv-profiles-note", NOTE), panelHost, list);
  host.append(screen);

  let opened: Profiles | undefined;
  const act = (): Profiles | undefined => opened;
  add.addEventListener("click", () => act()?.newProfile());
  let panel: Panel | null = null;
  let drawn = "";

  const show = (view: ProfilesView): void => {
    add.disabled = view.edit !== null || view.busy;
    if (view.edit === null) {
      panel?.element.remove();
      panel = null;
    } else {
      if (panel === null || panel.key !== view.edit.key) {
        panel?.element.remove();
        panel = makePanel(view.edit, {
          typeName: (text) => act()?.typeName(text),
          tick: (model, on) => act()?.tick(model, on),
          save: () => void act()?.save(),
          cancel: () => act()?.cancel(),
          askRemove: () => act()?.askRemove(),
          cancelRemove: () => act()?.cancelRemove(),
          remove: () => void act()?.remove(),
        });
        panelHost.append(panel.element);
        panel.show(view.edit, view.busy);
        panel.element.querySelector<HTMLInputElement>(".rv-profiles-name-box")?.focus();
      } else {
        panel.show(view.edit, view.busy);
      }
    }
    const text = JSON.stringify([view.cards, view.busy]);
    if (text === drawn) {
      return;
    }
    drawn = text;
    list.replaceChildren(...view.cards.map((card) => cardLine(card, view.busy, act)));
  };

  opened = openProfiles(
    {
      profiles,
      refresh: () => profiles.refresh(),
      async stage(edit) {
        const made = profileChange(edit);
        const outcome = await settings.stage(PROFILE_LIST, (current) => made.change(current));
        return { outcome, missing: made.missing() };
      },
      switchTo: switchProfile,
      applyNeedsRestart: () => changes.now().restart,
      restart: (text) => (text === null ? clearRestart() : setRestart(text)),
      notify: (text) => notify("error", text),
    },
    show,
  );
  return () => opened?.stop();
}
