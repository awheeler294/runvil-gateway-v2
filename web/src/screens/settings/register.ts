// The Settings screen (`#/settings`, decision 281): the rail's Settings
// item, as the owner's design has it, with the list of the sections built so
// far on the left, each at `#/settings/<section>` (S-20.7). The sections sign
// themselves up (registerPart with the slot `settings`); this screen names
// none of them.

import { registerScreen, sectionsFor } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/settings",
  title: "Settings",
  menu: { label: "Settings", icon: "⚙", order: 60 },
  modes: ["browser", "panel"],
  subpages: (mode) => sectionsFor(mode).map((section) => section.key),
  render: draw,
});
