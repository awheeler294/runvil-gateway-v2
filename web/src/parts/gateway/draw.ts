// Draws the Gateway section (`#/settings/gateway`; S-20.25's Gateway part
// and S-20.28; the owner's approved sketch sketches/stop-button.html): the
// settings list from `GET /admin/config` (a changeable value is a box whose
// change is staged into the changes bar, S-20.21; the others are read only),
// and, at the bottom in a box of its own, "Stop the Gateway" (browser only).
// It asks first in the page's own box, shows a refusal as a red notice, and
// on acceptance replaces the section with the stopped words.

import { forget, get, pageMode, readHere, stopGateway } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import type { Stop } from "../../core/store.ts";
import { markStopped } from "../../services/gateway-stopped.ts";
import { type KeyPath, settings } from "../../services/stage-settings.ts";
import { type StopReply, type StopView, openStop } from "./controller.ts";
import { type GatewayRow, readGateway, valueFor } from "./read.ts";
import { LIST_HEADING, NO, NO_SETTINGS, QUESTION, STOPPED, STOP_BUTTON, STOP_HEADING, STOP_NOTE, YES } from "./words.ts";

import "./gateway.css";

/** The page's `POST /shutdown`, as the controller's reply. */
async function stopReply(): Promise<StopReply> {
  const answer = await stopGateway();
  if (answer !== undefined && answer.status >= 200 && answer.status < 300) {
    return { kind: "accepted" };
  }
  const read = answer === undefined ? undefined : readHere(answer);
  return { kind: "refused", words: read !== undefined && "words" in read ? read.words : "The Gateway did not stop." };
}

function button(className: string, text: string, onClick: () => void): HTMLButtonElement {
  const made = element("button", className, text);
  made.type = "button";
  made.addEventListener("click", onClick);
  return made;
}

/** Draws the section into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const place = element("div", "rv-gateway");
  host.append(place);
  const list = element("div", "rv-gw-list");
  const notice = element("div", "rv-gw-err");
  notice.hidden = true;
  notice.setAttribute("role", "alert");
  const box = element("div", "rv-gw-stop");
  place.append(element("p", "rv-gw-grp", LIST_HEADING), notice, list, box);
  let closed = false;

  const stage = async (row: GatewayRow, typed: string): Promise<void> => {
    const path = row.key.split(".") as unknown as KeyPath;
    const value = valueFor(typed, row.kind);
    const outcome = await settings.stage(path, () => value);
    if (closed) {
      return;
    }
    const message =
      outcome.kind === "refused"
        ? (outcome.refusal.problems[0]?.message ?? outcome.refusal.message)
        : outcome.kind === "stale"
          ? outcome.message
          : outcome.kind === "failed"
            ? "The change was not staged."
            : null;
    notice.hidden = message === null;
    notice.textContent = message;
  };

  const drawRows = (rows: readonly GatewayRow[]): void => {
    list.replaceChildren(
      ...(rows.length === 0 ? [element("p", "rv-gw-none", NO_SETTINGS)] : []),
      ...rows.map((row) => {
        const line = element("div", row.editable ? "rv-gw-row" : "rv-gw-row rv-gw-ro");
        const name = element("div", "rv-gw-k", row.name);
        if (row.keyLine !== null) {
          name.append(element("small", "rv-gw-key", row.keyLine));
        }
        const value = element("div", "rv-gw-v");
        if (row.editable) {
          const input = element("input", "rv-gw-input");
          input.type = "text";
          input.value = row.value;
          input.autocomplete = "off";
          input.spellcheck = false;
          input.setAttribute("aria-label", row.key);
          input.addEventListener("change", () => void stage(row, input.value));
          value.append(input);
        } else {
          value.textContent = row.value;
        }
        const note = element("div", "rv-gw-m");
        note.append(`Takes effect: ${row.applies}.`, element("br", ""), row.note);
        line.append(name, value, note);
        return line;
      }),
    );
  };

  const drawStop = (view: StopView): void => {
    if (view.phase === "stopped") {
      // The section gives way to the stopped words; the Settings screen takes its side list away.
      markStopped();
      const words = element("p", "rv-gw-stopped", STOPPED);
      words.setAttribute("role", "status");
      place.replaceChildren(words);
      return;
    }
    box.hidden = !view.shown;
    if (!view.shown) {
      box.replaceChildren();
      return;
    }
    const parts: HTMLElement[] = [element("p", "rv-gw-grp", STOP_HEADING), element("p", "rv-gw-note", STOP_NOTE)];
    if (view.phase === "asking") {
      const ask = element("div", "rv-gw-ask");
      ask.append(
        element("span", "rv-gw-q", QUESTION),
        button("rv-gw-yes", YES, () => void stop.press("stop")),
        button("rv-gw-no", NO, () => void stop.press("cancel")),
      );
      parts.push(ask);
    } else {
      parts.push(button("rv-gw-danger", STOP_BUTTON, () => void stop.press("ask")));
      if (view.error !== null) {
        const red = element("div", "rv-gw-err", view.error);
        red.setAttribute("role", "alert");
        parts.push(red);
      }
    }
    box.replaceChildren(...parts);
  };
  const stop = openStop({ mode: pageMode, stop: stopReply }, drawStop);

  forget("/admin/config");
  void get("/admin/config").then((config) => {
    if (!closed) {
      drawRows(readGateway(config));
    }
  });
  return () => {
    closed = true;
  };
}
