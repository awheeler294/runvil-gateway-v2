// Try it as the owner's approved sketch sketches/api-try-it.html draws it
// (E-2.4; decision 537), under an opened route's description: the orange
// Try it with its line; greyed under a changing route in this first
// version; the dashed box with the reason under a route with no Try it.
// Opened: "Try it", the sign-in pill and Close; the boxes under "In the
// address", "After ? in the address" and "Headers", with "required" and a
// help line (a key header gets no box, only a line saying it is left out),
// or "This route takes nothing: just Send."; Send with the address kept up
// to date while typing; "Sending…"; then the answer: its status and plain
// words, the time, Copy, Content-Type, the bytes received and ETag, the box
// for a 401 or a refusal, and the body or "No body."; or a plain line when
// nothing was sent or no answer came in time. Everything is set as text.

import { element } from "../../core/frame.ts";
import type { RouteRow } from "../../services/api-docs.ts";
import type { Place, TryBox } from "../../services/try-it.ts";
import { type ShownAnswer, buildRequest } from "../../services/try-request.ts";
import type { Press } from "./controller.ts";
import type { Pill, TryView } from "./try-controller.ts";

type Act = (press: Press) => void;

/** The line beside Try it on a reading route (the sketch's). */
export const READING_HINT = "Sends a real request to this Gateway; it changes nothing.";

/** The line beside the greyed Try it of a changing route in this first version (the sketch's). */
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

/** The address line: the method in bold, then the address. */
function setAddress(line: HTMLElement, method: string, address: string): void {
  line.replaceChildren(element("b", "", method), ` ${address}`);
}

/** One box's label and its input (or the line saying it is left out). */
function boxRow(box: TryBox, value: string, typed: (box: TryBox, value: string) => void): HTMLElement[] {
  const label = element("div", "rv-try-label", box.name);
  if (box.required) {
    label.append(element("span", "rv-api-required", "required"));
  }
  if (box.secret) {
    label.append(element("small", "", box.place === "header" ? "header" : "after ?"));
    return [label, element("div", "rv-try-help rv-try-left-out", LEFT_OUT)];
  }
  const input = element("input", "rv-try-input");
  input.type = "text";
  input.spellcheck = false;
  input.value = value;
  input.dataset["id"] = box.id;
  input.setAttribute("aria-label", box.name);
  input.addEventListener("input", () => typed(box, input.value));
  const cell = element("div", "rv-try-cell");
  cell.append(input);
  if (box.help !== "") {
    cell.append(element("div", "rv-try-help", box.help));
  }
  return [label, cell];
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
    box.append(element("div", `rv-try-why rv-try-${answer.why.tone}`, answer.why.words));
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
  const update = (): void => {
    const built = buildRequest(route.path, trying.boxes, values);
    setAddress(address, route.method, built.address);
    send.disabled = trying.sending || !built.ready;
  };
  const typed = (one: TryBox, value: string): void => {
    values[one.id] = value;
    act({ does: "try-type", id: one.id, value });
    update();
  };
  if (trying.boxes.length === 0) {
    box.append(element("div", "rv-try-help rv-try-nothing", "This route takes nothing: just Send."));
  } else {
    const grid = element("div", "rv-try-grid");
    for (const [place, words] of PLACES) {
      const here = trying.boxes.filter((one) => one.place === place);
      if (here.length > 0) {
        grid.append(element("div", "rv-try-sec", words));
        for (const one of here) {
          grid.append(...boxRow(one, values[one.id] ?? "", typed));
        }
      }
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
  const reading = verdict.kind === "reading";
  const row = element("div", "rv-try-row");
  const open = button("rv-try-open", "Try it", () => act({ does: "try", key: route.key }));
  open.disabled = !reading;
  row.append(open, element("span", "rv-try-hint", reading ? READING_HINT : FIRST_VERSION));
  return row;
}
