// The API section of Settings (`#/settings/api`, decisions 512 and 522):
// every route this Gateway answers, described from its own code (E-2.4),
// as the owner's approved sketch sketches/settings-api.html draws it. Last
// in the design's order (decision 479): System 10, Gateway 20, Engines 30,
// …, About 80, API 90. Inside Workshop's panel it shows one line (C-8.4).
// The same view is the whole `/docs` page (decisions 512 and 520).

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "settings",
  key: "api",
  label: "API",
  order: 90,
  modes: ["browser", "panel"],
  alsoOnDocs: true,
  mount: draw,
});
