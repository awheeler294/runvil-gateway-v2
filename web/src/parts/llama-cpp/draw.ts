// Draws llama.cpp inside the Engines section (S-20.31, decision 479) and
// connects it to the Gateway: the llama.cpp routes through the page's calls
// (in Workshop's panel, through the bridge), a refusal shown as its message (S-20.6), and the job asked
// every second only while the page shows (core/poll.ts). Each card is
// drawn again only when what it shows changed, so the job's progress every
// second never replaces a button under the mouse.

import { type PathOf, jsonOf, parsed, report, send } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import { notify } from "../../core/notices.ts";
import { every } from "../../core/poll.ts";
import type { Stop } from "../../core/store.ts";
import { type Act, buildsCard, jobCard, mainCard } from "./cards.ts";
import { type LlamaDeps, type Posted, openLlama } from "./controller.ts";
import { readRefusal } from "./read.ts";
import { LATER_ENGINES } from "./words.ts";

import "./llama.css";

const GETS: Record<"update" | "backend" | "notes", PathOf<"GET">> = {
  update: "/admin/llama/update",
  backend: "/admin/llama/backend",
  notes: "/admin/llama/release-notes",
};

const POSTS: Record<"update" | "install" | "backend", PathOf<"POST">> = {
  update: "/admin/llama/update",
  install: "/admin/llama/install",
  backend: "/admin/llama/backend",
};

/** The page's own routes. */
const PAGE: LlamaDeps = {
  async get(route) {
    return report(await send("GET", GETS[route], null));
  },
  async post(route, body): Promise<Posted> {
    const answer = await send("POST", POSTS[route], body);
    const value = jsonOf(answer);
    if (value !== undefined) {
      return { ok: true, value };
    }
    // A refusal the section may turn into a question (S-13.25, S-13.42).
    if (answer !== undefined && (answer.status === 400 || answer.status === 409)) {
      const refusal = readRefusal(parsed(answer.body));
      if (refusal !== undefined) {
        return { ok: false, ...refusal };
      }
    }
    report(answer);
    return null;
  },
  every: (intervalMs, task) => every(intervalMs, task),
  notify,
};

/** One place of the section, drawn again only when what it shows changed. */
function place(host: HTMLElement): (key: unknown, draw: () => HTMLElement[]) => void {
  let shown: string | undefined;
  return (key, draw) => {
    const text = JSON.stringify(key);
    if (text !== shown) {
      shown = text;
      host.replaceChildren(...draw());
    }
  };
}

/** Draws the section into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  // Inside Engines (decision 479), llama.cpp under its own heading.
  const heading = element("h2", "rv-llama-heading", "llama.cpp");
  const note = element("p", "rv-llama-page-note", "The program that runs local models.");
  const job = element("div", "rv-llama-place");
  const main = element("div", "rv-llama-place");
  const builds = element("div", "rv-llama-place");
  // The engines planned for later, below llama.cpp (S-22.25, decision 623).
  const later = element("p", "rv-llama-later", LATER_ENGINES);
  host.append(heading, note, job, main, builds, later);
  const places = { job: place(job), main: place(main), builds: place(builds) };
  // Pressed only after the section is open.
  const act: Act = (press) => llama.press(press);
  const llama = openLlama(PAGE, (view) => {
    places.job([view.job, view.outcome], () => jobCard(view));
    places.main([view.installed, view.install, view.unmanaged, view.question, view.notes, view.busy], () => mainCard(view, act));
    places.builds([view.builds, view.question, view.busy], () => buildsCard(view, act));
  });
  return () => llama.stop();
}
