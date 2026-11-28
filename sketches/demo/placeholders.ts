// The demo's placeholders (milestone 17.9): the Settings sections the
// page will have (decision 479: System, Engines, Secrets, Security and
// General, named Gateway before decision 622) but that are not built yet (Secrets since 18.9, Security since 18.10), each a plain labelled card. They
// sign up with the page's own registry, in the demo only; the Gateway's
// page has no such entries.

import { registerPart } from "../../web/src/core/registry.ts";

/** The sections not built yet: name in the address, words, place in the list, when. */
const LATER: readonly (readonly [string, string, number, string])[] = [
  ["general", "General", 20, "The Stop button and Launch at Login."],
];

for (const [key, label, order, what] of LATER) {
  registerPart({
    slot: "settings",
    key,
    label,
    order,
    modes: ["browser", "panel"],
    mount(host) {
      const card = document.createElement("div");
      card.className = "demo-placeholder";
      const title = document.createElement("h2");
      title.textContent = label;
      const note = document.createElement("p");
      note.className = "demo-placeholder-note";
      note.textContent = "Not built yet — coming in a later sprint";
      const plan = document.createElement("p");
      plan.textContent = what;
      card.append(title, note, plan);
      host.append(card);
    },
  });
}
