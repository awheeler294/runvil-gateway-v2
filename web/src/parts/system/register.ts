// The System section of Settings (`#/settings/system`, S-20.7), first in the
// design's order (decisions 280 and 281): System 10, Gateway 20, llama.cpp
// 30, Workshop 40, Dominions 50, Endpoints 60, Tools 70, About 80. Today it
// holds only the Caches card (S-20.33, the owner's approved sketch
// sketches/models-on-computer.html); the mock's other System content comes
// with feature 35.

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "settings",
  key: "system",
  label: "System",
  order: 10,
  modes: ["browser", "panel"],
  mount: draw,
});
