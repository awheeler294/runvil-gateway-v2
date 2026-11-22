// The llama.cpp section's cards (S-20.31), as the owner's approved sketch
// draws them (sketches/llama-cpp.html): the job with its bar and message,
// or how it ended; Installed (release, build, age, update, "What's new");
// Install llama.cpp (a build choice, Automatic first); Builds for this
// computer (one row per build, with Switch); and each question, in place
// under its button. Everything from the Gateway is set as text; a release
// note's "release page" is a link only when it goes to GitHub (S-13.30).

import { element } from "../../core/frame.ts";
import type { LlamaView, Press } from "./controller.ts";

/** What a card's buttons do. */
export type Act = (press: Press) => void;

/** A button with its class, words and action; it waits while `busy`. */
function button(className: string, words: string, act: () => void, busy = false): HTMLButtonElement {
  const made = element("button", className, words);
  made.type = "button";
  made.disabled = busy;
  made.addEventListener("click", act);
  return made;
}

/** A card with its title. */
function card(className: string, title: string): HTMLElement {
  const made = element("section", `rv-llama-card ${className}`);
  made.append(element("h3", "rv-llama-title", title));
  return made;
}

/** A row of the card. */
function row(...children: (Node | string)[]): HTMLElement {
  const made = element("div", "rv-llama-row");
  made.append(...children);
  return made;
}

/** The question shown under the button of `where`, if it is asked there. */
function question(view: LlamaView, where: "update" | "install" | "switch", act: Act): HTMLElement[] {
  const asked = view.question;
  if (asked === null || asked.where !== where) {
    return [];
  }
  const box = element("div", "rv-llama-question");
  box.setAttribute("role", "alertdialog");
  const actions = element("div", "rv-llama-question-actions");
  actions.append(
    button(asked.danger ? "rv-llama-yes rv-llama-danger" : "rv-llama-yes rv-llama-btn", asked.yes, () => act({ does: "yes" })),
    button("rv-llama-no rv-llama-btn2", "Cancel", () => act({ does: "no" })),
  );
  box.append(element("span", "rv-llama-question-text", asked.text), actions);
  return [box];
}

/** The job running, or how the last one followed here ended. */
export function jobCard(view: LlamaView): HTMLElement[] {
  if (view.job !== null) {
    const shown = card("rv-llama-job", view.job.title);
    const bar = element("div", "rv-llama-bar");
    bar.setAttribute("role", "progressbar");
    bar.setAttribute("aria-valuenow", String(view.job.percent));
    const fill = element("i", "");
    fill.style.width = `${view.job.percent}%`;
    bar.append(fill);
    shown.append(bar, row(element("span", "rv-llama-message", view.job.message)));
    return [shown];
  }
  if (view.outcome !== null) {
    const shown = element("div", `rv-llama-outcome ${view.outcome.kind === "ok" ? "rv-llama-done" : "rv-llama-failed"}`);
    shown.setAttribute("role", "status");
    shown.append(...view.outcome.lines.map((line) => element("div", "rv-llama-outcome-line", line)));
    return [shown];
  }
  return [];
}

/** The release notes, while open. */
function notesList(view: LlamaView): HTMLElement[] {
  if (view.notes === null) {
    return [];
  }
  const list = element("ul", "rv-llama-notes");
  // As the sketch: the tag in bold, the summary as text, then "release page".
  for (const change of view.notes.items) {
    const item = element("li", "rv-llama-change");
    if (change.tag !== null) {
      item.append(element("b", "rv-llama-change-tag", change.tag));
    }
    item.append(element("span", "rv-llama-summary", change.summary));
    if (change.url !== null) {
      const anchor = element("a", "rv-llama-link", "release page");
      anchor.href = change.url;
      anchor.target = "_blank";
      anchor.rel = "noopener noreferrer";
      item.append(" ", anchor);
    }
    list.append(item);
  }
  for (const line of [view.notes.more, view.notes.problem]) {
    if (line !== null) {
      list.append(element("li", "rv-llama-more", line));
    }
  }
  return [list];
}

/** Installed, Install llama.cpp, or the reason the settings name the program. */
export function mainCard(view: LlamaView, act: Act): HTMLElement[] {
  if (view.installed !== null) {
    const now = view.installed;
    const shown = card("rv-llama-installed", "Installed");
    const facts = row(element("b", "rv-llama-tag", now.tag));
    if (now.build !== "") {
      facts.append(element("span", "rv-llama-pill rv-llama-build", now.build));
    }
    if (now.age !== null) {
      facts.append(element("span", "rv-llama-age", now.age));
    }
    if (now.update !== null) {
      facts.append(element("span", "rv-llama-pill rv-llama-acc rv-llama-available", now.update));
    } else if (now.upToDate) {
      facts.append(element("span", "rv-llama-pill rv-llama-good rv-llama-current", "Up to date"));
    }
    shown.append(facts);
    if (now.problem !== null) {
      shown.append(row(element("span", "rv-llama-problem", now.problem)));
    }
    if (now.updateButton !== null) {
      const actions = row(button("rv-llama-update rv-llama-btn", now.updateButton, () => act({ does: "update" }), view.busy));
      if (now.notesButton !== null) {
        actions.append(button("rv-llama-whatsnew rv-llama-btn2", now.notesButton, () => act({ does: "notes" })));
      }
      actions.classList.add("rv-llama-actions");
      shown.append(actions);
    }
    shown.append(...question(view, "update", act), ...notesList(view));
    return [shown];
  }
  if (view.install !== null) {
    const now = view.install;
    const shown = card("rv-llama-install", "Install llama.cpp");
    const pick = element("select", "rv-llama-pick");
    pick.setAttribute("aria-label", "Build to install");
    for (const choice of now.choices) {
      const option = element("option", "", choice.label);
      option.value = choice.value;
      option.selected = choice.value === now.pick;
      pick.append(option);
    }
    pick.addEventListener("change", () => act({ does: "pick", backend: pick.value }));
    const actions = row(pick, button("rv-llama-install-button rv-llama-btn", "Install llama.cpp", () => act({ does: "install" }), view.busy));
    actions.classList.add("rv-llama-actions");
    shown.append(row(element("span", "rv-llama-where", now.text)), actions, ...question(view, "install", act));
    return [shown];
  }
  if (view.unmanaged !== null) {
    const shown = card("rv-llama-unmanaged", "Installed");
    shown.append(row(element("span", "rv-llama-reason", view.unmanaged)));
    return [shown];
  }
  return [];
}

/** Builds for this computer, with Switch. */
export function buildsCard(view: LlamaView, act: Act): HTMLElement[] {
  const now = view.builds;
  if (now === null) {
    return [];
  }
  const shown = card("rv-llama-builds", "Builds for this computer");
  const intro = row("Automatic choice for this computer: ", element("b", "rv-llama-automatic", now.automatic), ".");
  if (now.newest !== null) {
    intro.append(" Newest release: ", element("b", "rv-llama-newest", now.newest), ".");
  }
  shown.append(intro);
  if (now.problem !== null) {
    shown.append(row(element("span", "rv-llama-problem", now.problem)));
  }
  const table = element("table", "rv-llama-table");
  for (const build of now.rows) {
    const line = element("tr", "rv-llama-build-row");
    line.dataset["backend"] = build.backend;
    const name = element("td", "rv-llama-build-label", build.label);
    if (build.installed) {
      name.append(" ", element("span", "rv-llama-pill rv-llama-good", "installed"));
    }
    const action = element("td", "rv-llama-r");
    if (build.canSwitch) {
      action.append(button("rv-llama-switch rv-llama-btn2", "Switch", () => act({ does: "switch", backend: build.backend }), view.busy));
    }
    line.append(element("td", "rv-llama-key", build.backend), name, element("td", "rv-llama-size", build.size), action);
    table.append(line);
  }
  shown.append(table, ...question(view, "switch", act));
  return [shown];
}
