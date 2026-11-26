// The Engines section of Settings (`#/settings/engines`, decision 479), with
// llama.cpp inside under its own heading (S-20.31): the installed release and build, its update and "What's new", the builds this
// computer can use with Switch, the install when the Gateway has none of its
// own, and the job's progress. Its place is after Gateway in the design's
// order (decisions 280, 281 and 479): System 10, Gateway 20, Engines 30,
// Workshop 40, Dominions 50, Endpoints 60, Tools 70, About 80. Other
// engines join it with feature 33.

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "settings",
  key: "engines",
  label: "Engines",
  order: 30,
  modes: ["browser", "panel"],
  mount: draw,
});
