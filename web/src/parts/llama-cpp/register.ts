// The llama.cpp section of Settings (`#/settings/llama-cpp`, S-20.31): the
// installed release and build, its update and "What's new", the builds this
// computer can use with Switch, the install when the Gateway has none of its
// own, and the job's progress. Its place is after Gateway in the design's
// order (decisions 280 and 281): System 10, Gateway 20, llama.cpp 30,
// Workshop 40, Dominions 50, Endpoints 60, Tools 70, About 80.

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "settings",
  key: "llama-cpp",
  label: "llama.cpp",
  order: 30,
  modes: ["browser", "panel"],
  mount: draw,
});
