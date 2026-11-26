// Draws the chosen provider's panel on Add a model, Remote (S-20.19), as
// the owner's design lays it out: its mark, name, tier chip, count and
// "live" or "stale"; the stale note; the type and family boxes, "＋ Add
// selected (<n> of <m>)" and "✓ Key set"; then its models, each with a
// tick box or "✓ Added", its name, "+<n> snapshots", kind, date, context
// and ability chips. With no provider chosen, "Select a provider". The
// add button does nothing yet (16.7 stages it), so it stays disabled.
// Everything from the sheet is set as text (S-20.29). The panel is drawn
// again only when it changed, and the focused control keeps the focus.

import { element } from "../../core/frame.ts";
import { snapshotsLabel } from "../../services/sheet-words.ts";
import { PANEL_SIZE } from "../../core/logos.ts";
import { markElement } from "../../core/mark.ts";
import { type ModelRow, NOTHING_CHOSEN, type PanelView } from "./view.ts";

import "./panel.css";

/** What the panel's controls do. */
export interface PanelActions {
  kind(kind: string): void;
  family(family: string | null): void;
  tick(id: string, on: boolean): void;
  snapshots(id: string): void;
}

/** The focus key of a control, so it is focused again after a redraw. */
const FOCUS = "data-rv-focus";

/** A `<select>` of `options`, `chosen` selected. */
function select(className: string, label: string, options: readonly { value: string; label: string }[], chosen: string): HTMLSelectElement {
  const made = element("select", className);
  made.setAttribute("aria-label", label);
  made.setAttribute(FOCUS, className);
  for (const option of options) {
    const item = element("option", "", option.label);
    item.value = option.value;
    made.append(item);
  }
  made.value = chosen;
  return made;
}

/** One model's row. */
function modelElement(row: ModelRow, actions: PanelActions): HTMLLabelElement {
  const item = element("label", "rv-prov-mrow");
  item.classList.toggle("rv-prov-variant", row.snapshot);
  item.classList.toggle("rv-prov-is-added", row.added);
  if (row.added) {
    item.append(element("span", "rv-prov-added", "✓ Added"));
  } else {
    const box = element("input", "rv-prov-tick");
    box.type = "checkbox";
    box.checked = row.ticked;
    box.setAttribute(FOCUS, `tick ${row.id}`);
    box.addEventListener("change", () => actions.tick(row.id, box.checked));
    item.append(box);
  }
  const name = element("div", "rv-prov-mname");
  name.append(element("span", "rv-prov-mlabel", row.label));
  if (row.snapshots > 0) {
    const label = snapshotsLabel(row.snapshots);
    const toggle = element("button", "rv-prov-snaps", row.open ? label.replace(/^\+/, "−") : label);
    toggle.type = "button";
    toggle.setAttribute("aria-expanded", String(row.open));
    toggle.setAttribute(FOCUS, `snaps ${row.id}`);
    toggle.addEventListener("click", (event) => {
      event.preventDefault();
      actions.snapshots(row.id);
    });
    name.append(toggle);
  }
  const meta = element("div", "rv-prov-mmeta");
  meta.append(element("span", "rv-prov-mkind", row.kind));
  if (row.date !== null) {
    meta.append(element("span", "rv-prov-mdate", `· ${row.date}`));
  }
  const main = element("div", "rv-prov-mmain");
  main.append(name, meta);
  const right = element("div", "rv-prov-mright");
  const at = row.context.lastIndexOf(" ");
  if (at > 0) {
    const context = element("div", "rv-prov-mctx");
    context.append(element("b", "", row.context.slice(0, at)), row.context.slice(at));
    right.append(context);
  }
  if (row.abilities.length > 0) {
    const chips = element("div", "rv-prov-mcaps");
    chips.append(...row.abilities.map((ability) => element("span", "rv-prov-mcap", ability)));
    right.append(chips);
  }
  item.append(main, right);
  return item;
}

/** The panel of `view`. */
function panelElements(view: PanelView, actions: PanelActions): HTMLElement[] {
  const head = element("div", "rv-prov-dhead");
  const main = element("div", "rv-prov-dmain");
  const sub = element("div", "rv-prov-dsub");
  sub.append(
    element("span", `rv-prov-tier rv-tier-${view.tier.replace(/[^a-z]/g, "")}`, view.tierWord),
    element("span", "rv-prov-dcount", view.count),
    element("span", "rv-prov-live", `· ${view.live}`),
  );
  main.append(element("h2", "rv-prov-dtitle", view.displayName), sub);
  head.append(markElement(view.mark, "rv-prov-dlogo", PANEL_SIZE), main);
  const out: HTMLElement[] = [head];
  if (view.staleNote !== null) {
    out.push(element("div", "rv-prov-stale-note", view.staleNote));
  }
  if (view.rows === null) {
    return out;
  }
  const bar = element("div", "rv-prov-pickbar");
  const type = select("rv-prov-type", "Type", view.kinds.map((one) => ({ value: one.kind, label: one.label })), view.kind ?? "");
  type.addEventListener("change", () => actions.kind(type.value));
  const family = select(
    "rv-prov-family",
    "Family",
    [{ value: "", label: view.allFamilies }, ...view.families.map((one) => ({ value: one, label: one }))],
    view.family ?? "",
  );
  family.addEventListener("change", () => actions.family(family.value === "" ? null : family.value));
  const add = element("button", "rv-prov-add", view.add);
  add.type = "button";
  add.disabled = true;
  bar.append(type, family, add);
  if (view.keySet) {
    bar.append(element("span", "rv-prov-keyset", "✓ Key set"));
  }
  const models = element("div", "rv-prov-models");
  if (view.rows.length === 0) {
    models.append(element("div", "rv-prov-nomodels", "No models."));
  } else {
    models.append(...view.rows.map((row) => modelElement(row, actions)));
  }
  out.push(bar, models);
  return out;
}

/** "Select a provider", with no provider chosen. */
function nothingChosen(): HTMLElement {
  const box = element("div", "rv-prov-ph");
  box.append(element("b", "", NOTHING_CHOSEN.title), element("span", "", NOTHING_CHOSEN.text));
  return box;
}

/** Draws the panel into `host`; gives what shows a panel (`null`: none chosen). */
export function drawPanel(host: HTMLElement, actions: PanelActions): (view: PanelView | null) => void {
  let drawn: string | undefined;
  return (view) => {
    const text = JSON.stringify(view);
    if (text === drawn) {
      return;
    }
    drawn = text;
    const focused = document.activeElement;
    const key = focused instanceof HTMLElement && host.contains(focused) ? focused.getAttribute(FOCUS) : null;
    host.replaceChildren(...(view === null ? [nothingChosen()] : panelElements(view, actions)));
    if (key !== null) {
      const again = Array.from(host.querySelectorAll<HTMLElement>(`[${FOCUS}]`)).find((one) => one.getAttribute(FOCUS) === key);
      again?.focus();
    }
  };
}
