// The API screen's view in a browser (E-2.4), as the owner's approved
// sketch sketches/settings-api.html draws it: the heading, the version and
// OpenAPI pills, "Open in a new tab ↗" (on the API screen only, not on
// `/docs`, which this same code draws), the note, the two pill tabs, the
// filter box with "Expand all" and "Collapse all" beside it (decision 532,
// placed as sketches/api-try-it.html places them) and "n of N", the groups
// and an opened route (description, name for programs, sign-in, marks,
// parameters, example request, answers by status) and the Settings
// reference (a card per section, opened and closed by its head like a route
// group, a row per key with its kind, meaning, default and allowed values,
// "Takes effect: …" and its marks). Under an opened route's description,
// Try it (draw-try.ts, decision 537). The heading, the filter box and its
// buttons are drawn once, so typing never loses the box; the list is drawn
// again on each change, and a Try it box being typed in keeps the focus and
// its place in the text through it (a late revision read draws it again while
// the person types). Everything from the description is set as text.

import { element } from "../../core/frame.ts";
import { type Mark, type RouteRow, signInWords } from "../../services/api-docs.ts";
import { settingLine } from "../../services/settings-ref.ts";
import type { ApiView, Press, ShownGroup, ShownSection, Tab } from "./controller.ts";
import { tryPart } from "./draw-try.ts";
import type { TryView } from "./try-controller.ts";

/** The note under the heading (the sketch's). */
const NOTE =
  "Every route this Gateway answers and every setting it reads, described from its own code, so this always matches what this Gateway does. " +
  "For people and programs that use the Gateway directly. " +
  "Open a route and press Try it to send it to this Gateway and see the real answer.";

const PLACEHOLDER: Readonly<Record<Tab, string>> = {
  routes: "Filter by address, name or words",
  settings: "Filter by section, setting or words",
};

type Shown = Extract<ApiView, { kind: "shown" }>;
type Act = (press: Press) => void;

/** The words of the two buttons beside the filter box (decision 532). */
export const EXPAND_ALL = "Expand all";
export const COLLAPSE_ALL = "Collapse all";

/** A button with its class and words, doing `act`. */
function button(className: string, words: string, act: () => void): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.addEventListener("click", act);
  return made;
}

/** The marks, in plain words with the code name on hover. */
function marksBox(marks: readonly Mark[]): HTMLElement {
  const box = element("span", "rv-api-marks");
  for (const mark of marks) {
    const one = element("span", `rv-api-mk rv-api-mk-${mark.kind}`, mark.words);
    one.title = mark.code;
    box.append(one);
  }
  return box;
}

/** The sign-in words, with the header names as code. */
function signInBox(route: RouteRow): HTMLElement {
  const box = element("span", "rv-api-signin");
  if (route.signIn !== "key") {
    box.textContent = signInWords(route.signIn);
    return box;
  }
  box.append(
    "The Gateway's key (",
    element("code", "", "Authorization: Bearer"),
    " or ",
    element("code", "", "x-api-key"),
    "), or the Settings page's sign-in",
  );
  return box;
}

/** A heading inside an opened route. */
function heading(words: string): HTMLElement {
  return element("h4", "rv-api-h4", words);
}

/** An example, as the sketch shows it. */
function example(body: string): HTMLElement {
  return element("pre", "rv-api-json", body);
}

/** The parameters table. */
function parameters(route: RouteRow): HTMLElement[] {
  if (route.parameters.length === 0) {
    return [];
  }
  const table = element("table", "rv-api-params");
  const head = element("tr", "");
  for (const words of ["Name", "Where", "What it is", "Example"]) {
    head.append(element("th", "", words));
  }
  table.append(head);
  for (const param of route.parameters) {
    const row = element("tr", "rv-api-param");
    const name = element("td", "rv-api-param-name", param.name);
    if (param.required) {
      name.append(element("span", "rv-api-required", "required"));
    }
    row.append(name, element("td", "", param.where), element("td", "", param.description), element("td", "rv-api-param-example", param.example));
    table.append(row);
  }
  return [heading("Parameters"), table];
}

/** The answers: a button per status, then the one chosen. */
function answers(route: RouteRow, status: string | null, act: Act): HTMLElement[] {
  if (route.answers.length === 0) {
    return [];
  }
  const tabs = element("div", "rv-api-status-tabs");
  for (const answer of route.answers) {
    const one = button(`rv-api-st${answer.status === status ? " rv-on" : ""}`, answer.label, () =>
      act({ does: "answer", key: route.key, status: answer.status }),
    );
    one.dataset["status"] = answer.status;
    one.setAttribute("aria-pressed", String(answer.status === status));
    tabs.append(one);
  }
  const chosen = route.answers.find((answer) => answer.status === status) ?? route.answers[0];
  const shown: HTMLElement[] = [heading("Answers"), tabs];
  if (chosen !== undefined) {
    shown.push(element("div", "rv-api-st-desc", chosen.description));
    if (chosen.body !== null) {
      shown.push(example(chosen.body));
    } else if (chosen.noBody) {
      shown.push(element("div", "rv-api-nobody", "No body."));
    }
  }
  return shown;
}

/** An opened route, with Try it under its description. */
function detail(route: RouteRow, status: string | null, trying: TryView | null, act: Act): HTMLElement {
  const box = element("div", "rv-api-detail");
  const facts = element("div", "rv-api-kv");
  facts.append(
    element("span", "rv-api-kv-key", "Name for programs"),
    element("span", "rv-api-name rv-api-kv-name", route.name),
    element("span", "rv-api-kv-key", "Sign in"),
    signInBox(route),
    element("span", "rv-api-kv-key", "Marks"),
    marksBox(route.marks),
  );
  box.append(element("p", "rv-api-desc", route.description), tryPart(route, trying, act), facts, ...parameters(route));
  if (route.request !== null) {
    box.append(heading("Example request body"), example(route.request));
  }
  box.append(...answers(route, status, act));
  return box;
}

/** A route's row, and its detail when opened. */
function routeBox(route: RouteRow, view: Shown, act: Act): HTMLElement {
  const isOpen = view.opened === route.key;
  const box = element("div", `rv-api-op${isOpen ? " rv-open" : ""}`);
  box.dataset["key"] = route.key;
  const row = element("button", "rv-api-op-row");
  row.type = "button";
  row.setAttribute("aria-expanded", String(isOpen));
  row.append(
    element("span", `rv-api-meth rv-api-m-${route.method}`, route.method),
    element("span", "rv-api-path", route.path),
    element("span", "rv-api-name", route.name),
    marksBox(route.marks),
  );
  row.addEventListener("click", () => act({ does: "route", key: route.key }));
  box.append(row);
  if (isOpen) {
    box.append(detail(route, view.status, view.trying, act));
  }
  return box;
}

/** A group, with its routes when open. */
function groupBox(group: ShownGroup, view: Shown, act: Act): HTMLElement {
  const box = element("div", "rv-api-group");
  box.dataset["group"] = group.name;
  const head = element("button", "rv-api-g-head");
  head.type = "button";
  head.setAttribute("aria-expanded", String(group.open));
  head.append(element("span", "rv-api-arrow", group.open ? "▾" : "▸"), element("span", "rv-api-g-name", group.name), element("span", "rv-api-n", group.size));
  head.addEventListener("click", () => act({ does: "group", name: group.name }));
  box.append(head);
  if (group.open) {
    box.append(...group.routes.map((route) => routeBox(route, view, act)));
  }
  return box;
}

/** A section of the Settings reference: its card, opened and closed by its head like a route group (decision 532), a row per key when open. */
function sectionBox(section: ShownSection, act: Act): HTMLElement {
  const box = element("div", "rv-api-group rv-api-section");
  box.dataset["section"] = section.name;
  const head = element("button", "rv-api-g-head");
  head.type = "button";
  head.setAttribute("aria-expanded", String(section.open));
  const count = section.rows.length;
  head.append(
    element("span", "rv-api-arrow", section.open ? "▾" : "▸"),
    element("span", "rv-api-path rv-api-sec-name", section.name),
    element("span", "rv-api-n", `${count} setting${count === 1 ? "" : "s"}`),
  );
  head.addEventListener("click", () => act({ does: "section", name: section.name }));
  box.append(head);
  if (!section.open) {
    return box;
  }
  const table = element("table", "rv-api-setref");
  for (const row of section.rows) {
    const line = element("tr", "rv-api-setting");
    line.dataset["key"] = row.key;
    const key = element("td", "rv-api-set-key", row.key);
    key.append(element("small", "rv-api-set-kind", row.kind));
    const meaning = element("td", "rv-api-set-desc", row.description);
    meaning.append(element("small", "rv-api-set-line", settingLine(row)));
    const applies = element("td", "rv-api-set-applies");
    if (row.applies !== null) {
      applies.append(marksBox([row.applies]));
    }
    const marks = element("td", "rv-api-set-marks");
    marks.append(marksBox(row.marks));
    line.append(key, meaning, applies, marks);
    table.append(line);
  }
  const wrap = element("div", "rv-api-setref-wrap");
  wrap.append(table);
  box.append(wrap);
  return box;
}

/** A group holding only words. */
function emptyBox(words: string): HTMLElement {
  const box = element("div", "rv-api-group");
  box.append(element("div", "rv-api-empty", words));
  return box;
}

/** The magnifier of the filter box. */
function magnifier(): SVGSVGElement {
  const ns = "http://www.w3.org/2000/svg";
  const svg = document.createElementNS(ns, "svg");
  svg.setAttribute("viewBox", "0 0 24 24");
  svg.setAttribute("aria-hidden", "true");
  const circle = document.createElementNS(ns, "circle");
  circle.setAttribute("cx", "11");
  circle.setAttribute("cy", "11");
  circle.setAttribute("r", "6");
  const handle = document.createElementNS(ns, "path");
  handle.setAttribute("d", "M16 16l4 4");
  svg.append(circle, handle);
  return svg;
}

/** "Open in a new tab ↗": `/docs` in a new browser tab, where the sign-in cookie still counts. */
function newTabLink(address: string): HTMLAnchorElement {
  const link = element("a", "rv-api-newtab", "Open in a new tab ↗");
  link.href = address;
  link.target = "_blank";
  link.rel = "noopener";
  return link;
}

/** A Try it box with the focus: its id, its place in the text and how far it is scrolled. */
interface Typing {
  readonly id: string;
  readonly start: number | null;
  readonly end: number | null;
  readonly direction: "forward" | "backward" | "none" | null;
  readonly scroll: number;
}

/** The Try it text box (or tick box) in `list` with the focus, or `null`. */
function typingIn(list: HTMLElement): Typing | null {
  const active = list.ownerDocument.activeElement;
  if (active === null || !list.contains(active) || active.closest(".rv-try") === null) {
    return null;
  }
  const box = active as HTMLInputElement | HTMLTextAreaElement;
  const id = box.dataset["id"];
  if (id === undefined || (box.tagName !== "INPUT" && box.tagName !== "TEXTAREA")) {
    return null;
  }
  const text = box.type !== "checkbox";
  return {
    id,
    start: text ? box.selectionStart : null,
    end: text ? box.selectionEnd : null,
    direction: text ? box.selectionDirection : null,
    scroll: box.scrollTop,
  };
}

/** Gives the focus back to `typing`'s box as drawn again in `list`, at the same place in its text. */
function keepTyping(list: HTMLElement, typing: Typing): void {
  const box = Array.from(list.querySelectorAll<HTMLInputElement | HTMLTextAreaElement>(".rv-try [data-id]")).find((one) => one.dataset["id"] === typing.id);
  if (box === undefined) {
    return;
  }
  box.focus({ preventScroll: true });
  if (box.type !== "checkbox" && typing.start !== null && typing.end !== null) {
    const length = box.value.length;
    box.setSelectionRange(Math.min(typing.start, length), Math.min(typing.end, length), typing.direction ?? "none");
  }
  box.scrollTop = typing.scroll;
}

/** The browser's view: drawn once (with "Open in a new tab ↗" when `newTab` is given), then kept up to date. */
export function browserView(host: HTMLElement, act: Act, newTab: string | null): (view: Shown) => void {
  const wrap = element("div", "rv-api");
  const head = element("div", "rv-api-head");
  const version = element("span", "rv-api-pill rv-api-version");
  const openapi = element("span", "rv-api-pill rv-api-openapi");
  head.append(element("span", "rv-api-title", "Runvil Gateway API"), version, openapi);
  if (newTab !== null) {
    head.append(newTabLink(newTab));
  }
  const routesTab = button("rv-api-tab", "", () => act({ does: "tab", tab: "routes" }));
  const settingsTab = button("rv-api-tab", "Settings reference", () => act({ does: "tab", tab: "settings" }));
  const tabs = element("div", "rv-api-tabs");
  tabs.append(routesTab, settingsTab);
  const input = element("input", "rv-api-filter");
  input.type = "text";
  input.setAttribute("aria-label", "Filter");
  input.addEventListener("input", () => act({ does: "filter", text: input.value }));
  const search = element("label", "rv-api-search");
  search.append(magnifier(), input);
  const expand = button("rv-api-fold-btn", EXPAND_ALL, () => act({ does: "all", open: true }));
  const collapse = button("rv-api-fold-btn", COLLAPSE_ALL, () => act({ does: "all", open: false }));
  const fold = element("span", "rv-api-fold");
  fold.append(expand, collapse);
  const count = element("span", "rv-api-count");
  const tools = element("div", "rv-api-tools");
  tools.append(tabs, search, fold, count);
  const list = element("div", "rv-api-list");
  wrap.append(head, element("p", "rv-api-note", NOTE), tools, list);
  host.replaceChildren(wrap);

  return (view) => {
    version.textContent = `version ${view.doc.version}`;
    openapi.textContent = `OpenAPI ${view.doc.openapi}`;
    routesTab.textContent = `Routes ${view.doc.total}`;
    for (const [tab, one] of [["routes", routesTab], ["settings", settingsTab]] as const) {
      one.classList.toggle("rv-on", view.tab === tab);
      one.setAttribute("aria-pressed", String(view.tab === tab));
    }
    input.placeholder = PLACEHOLDER[view.tab];
    if (input.value !== view.filter) {
      input.value = view.filter;
    }
    expand.disabled = !view.canExpand;
    collapse.disabled = !view.canCollapse;
    count.textContent = view.count ?? "";
    count.hidden = view.count === null;
    const typing = typingIn(list);
    if (view.empty !== null) {
      list.replaceChildren(emptyBox(view.empty));
    } else if (view.tab === "settings") {
      list.replaceChildren(...view.sections.map((section) => sectionBox(section, act)));
    } else {
      list.replaceChildren(...view.groups.map((group) => groupBox(group, view, act)));
    }
    if (typing !== null) {
      keepTyping(list, typing);
    }
  };
}
