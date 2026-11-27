// Try it as the owner's approved sketch sketches/api-try-it.html draws it
// (E-2.4; decision 537), under an opened route's description: the orange
// Try it with its line (reading, or a change asked first); greyed under a
// POST that changes no settings until 17.3; the dashed box with the reason
// under a route with no Try it. Opened: "Try it", the sign-in pill and
// Close; the boxes under "In the address", "After ? in the address" and
// "Headers", with "required" and a help line (a key header gets no box,
// only a line saying it is left out; the dry run is a tick box; the
// revision has "Read again"), and "Request body (JSON)" with its key line,
// "Back to the example" and, at once while typing, "This is not valid JSON
// yet: …"; or "This route takes nothing: just Send."; Send ("Send…" on a
// change, "Send (dry run: changes nothing)" for a dry run) with the address
// kept up to date while typing; "Sending…"; then the answer: its status and
// plain words, the time, Copy, Content-Type, the bytes received and ETag,
// the box for a 401, a refusal or a change (a 422's list of what to fix, a
// 412's "Read again", a 428's "Fill it in"), and the body or "No body."; or
// a plain line when nothing was sent or no answer came in time. "Are you
// sure?" is draw-sure.ts. Everything is set as text.

import { element } from "../../core/frame.ts";
import type { RouteRow } from "../../services/api-docs.ts";
import { type Place, type TryBox, isDryRun } from "../../services/try-it.ts";
import { BODY_ID, type ShownAnswer, type Why, buildBody, buildRequest } from "../../services/try-request.ts";
import type { Press } from "./controller.ts";
import { sureDialog } from "./draw-sure.ts";
import type { Pill, TryView } from "./try-controller.ts";

type Act = (press: Press) => void;

/** The line beside Try it on a reading route (the sketch's). */
export const READING_HINT = "Sends a real request to this Gateway; it changes nothing.";

/** The line beside Try it on a changing route (the sketch's). */
export const CHANGING_HINT = "Sends a real request that changes something; you are asked first.";

/** The line beside the greyed Try it of a POST that changes no settings, until 17.3 (the sketch's). */
export const FIRST_VERSION = "In the first version, Try it is for reading requests (GET) only.";

/** The pill's words. */
const PILL: Readonly<Record<Pill, string>> = {
  "signed-in": "Sent with this page's sign-in · no key typed or shown",
  open: "No sign-in needed",
  "signed-out": "Not signed in",
};

/** The headings of the boxes, by place. */
const PLACES: readonly (readonly [Place, string])[] = [
  ["path", "In the address"],
  ["query", "After ? in the address"],
  ["header", "Headers"],
];

/** The line in place of a key header's box. */
const LEFT_OUT = "Left out: it carries a key, and keys are never typed here.";

/** A button with its class and words, doing `act`. */
function button(className: string, words: string, act: () => void): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.addEventListener("click", act);
  return made;
}

/** A help line: `words`, then a link-like button doing `press`, then `after`. */
function helpWithLink(words: string, label: string, press: () => void, after = ""): HTMLElement {
  const help = element("div", "rv-try-help", words);
  help.append(button("rv-try-link", label, press));
  if (after !== "") {
    help.append(after);
  }
  return help;
}

/** The address line: the method in bold, then the address. */
function setAddress(line: HTMLElement, method: string, address: string): void {
  line.replaceChildren(element("b", "", method), ` ${address}`);
}

/** One box's input: the dry run's tick box, or a text box. */
function boxInput(box: TryBox, value: string, typed: (box: TryBox, value: string) => void): HTMLElement {
  if (isDryRun(box)) {
    const tick = element("input", "rv-try-tick");
    tick.type = "checkbox";
    tick.checked = value.trim() !== "";
    tick.dataset["id"] = box.id;
    tick.addEventListener("change", () => typed(box, tick.checked ? "true" : ""));
    const label = element("label", "rv-try-chk");
    label.append(tick, " Change nothing (dry run): only check it and show what would change");
    return label;
  }
  const input = element("input", "rv-try-input");
  input.type = "text";
  input.spellcheck = false;
  input.value = value;
  input.dataset["id"] = box.id;
  input.setAttribute("aria-label", box.name);
  input.addEventListener("input", () => typed(box, input.value));
  return input;
}

/** One box's label and its input (or the line saying it is left out). */
function boxRow(box: TryBox, value: string, typed: (box: TryBox, value: string) => void, act: Act): HTMLElement[] {
  const label = element("div", "rv-try-label", box.name);
  if (box.required) {
    label.append(element("span", "rv-api-required", "required"));
  }
  if (box.secret) {
    label.append(element("small", "", box.place === "header" ? "header" : "after ?"));
    return [label, element("div", "rv-try-help rv-try-left-out", LEFT_OUT)];
  }
  const cell = element("div", "rv-try-cell");
  cell.append(boxInput(box, value, typed));
  if (box.id === "query:revision") {
    cell.append(helpWithLink("Filled in from this page's last read of the settings. ", "Read again", () => act({ does: "try-reread" })));
  } else if (box.id === "header:If-Match") {
    cell.append(element("div", "rv-try-help", "Or send the revision here instead; leave it empty."));
  } else if (box.help !== "" && !isDryRun(box)) {
    cell.append(element("div", "rv-try-help", box.help));
  }
  return [label, cell];
}

/** The body box's rows: its label, the text box, its help line and the JSON line. */
function bodyRows(text: string, typed: (value: string) => void, act: Act): { rows: HTMLElement[]; error: HTMLElement } {
  const label = element("div", "rv-try-label rv-try-body-label", "body");
  label.append(element("small", "", "filled in from the example"));
  const box = element("textarea", "rv-try-input rv-try-body-box");
  box.spellcheck = false;
  box.value = text;
  box.rows = Math.min(10, text.split("\n").length + 1);
  box.dataset["id"] = BODY_ID;
  box.setAttribute("aria-label", "Request body (JSON)");
  box.addEventListener("input", () => typed(box.value));
  const error = element("div", "rv-try-bodyerr");
  const cell = element("div", "rv-try-cell");
  cell.append(box, helpWithLink('A key may only be sent back as "***" (keeps the current one). ', "Back to the example", () => act({ does: "try-reset-body" })), error);
  return { rows: [element("div", "rv-try-sec", "Request body (JSON)"), label, cell], error };
}

/** The box under an answer's status. */
function whyBox(why: Why, act: Act): HTMLElement {
  const box = element("div", `rv-try-why rv-try-${why.tone}`, why.words);
  if (why.link !== undefined) {
    box.append(" ", button("rv-try-link", why.link.label, () => act({ does: "try-reread" })), why.link.after);
  }
  if (why.items !== undefined) {
    const list = element("ul", "rv-try-fix");
    for (const item of why.items) {
      const line = element("li", "");
      line.append(element("code", "", item.pointer), `: ${item.message}`);
      list.append(line);
    }
    box.append(list);
  }
  return box;
}

/** The answer, as the sketch shows it. */
function answerBox(answer: ShownAnswer, copied: boolean, act: Act): HTMLElement {
  const box = element("div", "rv-try-answer");
  const head = element("div", "rv-try-ans-head");
  head.append(
    element("span", `rv-try-stat rv-try-${answer.tone}`, answer.status),
    element("span", "rv-try-plain", answer.plain),
    element("span", "rv-try-ms", answer.ms),
  );
  if (answer.body !== null) {
    head.append(button("rv-try-btn rv-try-copy", copied ? "Copied" : "Copy", () => act({ does: "try-copy" })));
  }
  box.append(head);
  if (answer.why !== null) {
    box.append(whyBox(answer.why, act));
  }
  const facts = element("div", "rv-try-facts");
  for (const [label, value] of answer.facts) {
    facts.append(element("span", "", label), element("span", "", value));
  }
  box.append(facts);
  box.append(answer.body === null ? element("div", "rv-api-nobody rv-try-nobody", "No body.") : element("pre", "rv-api-json rv-try-body", answer.body));
  return box;
}

/** Try it opened on `route`. */
function opened(route: RouteRow, trying: TryView, act: Act): HTMLElement {
  const box = element("div", "rv-try");
  const head = element("div", "rv-try-head");
  head.append(
    element("span", "rv-try-title", "Try it"),
    element("span", `rv-try-signin rv-try-pill-${trying.pill}`, PILL[trying.pill]),
    button("rv-try-btn rv-try-close", "Close", () => act({ does: "try-close" })),
  );
  box.append(head);
  const values: Record<string, string> = { ...trying.values };
  const send = button("rv-try-send", "Send", () => act({ does: "try-send" }));
  const address = element("span", "rv-try-addr");
  let bodyError: HTMLElement | null = null;
  const update = (): void => {
    const built = buildRequest(route.path, trying.boxes, values);
    const body = route.body === null ? null : buildBody(values[BODY_ID] ?? "", route.body.writeOnly);
    const dry = trying.boxes.some((one) => isDryRun(one) && (values[one.id] ?? "").trim() !== "");
    setAddress(address, route.method, built.address);
    send.disabled = trying.sending || !built.ready || body?.text === null;
    if (trying.kind === "reading") {
      send.textContent = "Send";
    } else {
      send.textContent = dry ? "Send (dry run: changes nothing)" : "Send…";
    }
    if (bodyError !== null) {
      bodyError.textContent = body?.error ?? "";
      bodyError.hidden = (body?.error ?? null) === null;
    }
  };
  const typed = (id: string, value: string): void => {
    values[id] = value;
    act({ does: "try-type", id, value });
    update();
  };
  if (trying.boxes.length === 0 && route.body === null) {
    box.append(element("div", "rv-try-help rv-try-nothing", "This route takes nothing: just Send."));
  } else {
    const grid = element("div", "rv-try-grid");
    for (const [place, words] of PLACES) {
      const here = trying.boxes.filter((one) => one.place === place);
      if (here.length > 0) {
        grid.append(element("div", "rv-try-sec", words));
        for (const one of here) {
          grid.append(...boxRow(one, values[one.id] ?? "", (which, value) => typed(which.id, value), act));
        }
      }
    }
    if (route.body !== null) {
      const made = bodyRows(values[BODY_ID] ?? "", (value) => typed(BODY_ID, value), act);
      grid.append(...made.rows);
      bodyError = made.error;
    }
    box.append(grid);
  }
  const row = element("div", "rv-try-sendrow");
  row.append(send, address);
  box.append(row);
  update();
  if (trying.sending) {
    box.append(element("div", "rv-try-sending", "Sending…"));
  } else if (trying.answer !== null) {
    box.append(answerBox(trying.answer, trying.copied, act));
  } else if (trying.line !== null) {
    box.append(element("div", "rv-try-line", trying.line));
  }
  if (trying.confirm !== null) {
    box.append(sureDialog(trying.confirm, act));
  }
  return box;
}

/** Try it's part under `route`'s description: the button, Try it opened, or the reason there is none. */
export function tryPart(route: RouteRow, trying: TryView | null, act: Act): HTMLElement {
  const verdict = route.tryIt;
  if (!verdict.offered) {
    return element("div", "rv-try-none", verdict.reason);
  }
  if (trying !== null && trying.key === route.key) {
    return opened(route, trying, act);
  }
  const ready = verdict.kind !== "light";
  const row = element("div", "rv-try-row");
  const open = button("rv-try-open", "Try it", () => act({ does: "try", key: route.key }));
  open.disabled = !ready;
  let hint = FIRST_VERSION;
  if (verdict.kind === "reading") {
    hint = READING_HINT;
  } else if (ready) {
    hint = CHANGING_HINT;
  }
  row.append(open, element("span", "rv-try-hint", hint));
  return row;
}
