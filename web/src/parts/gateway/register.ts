// The Gateway section of Settings (`#/settings/gateway`, S-20.25's Gateway
// part and S-20.28; the owner's approved sketch sketches/stop-button.html),
// second in the design's order after System. The settings list shows in a
// browser and in Workshop's panel; the Stop box only in a browser.

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "settings",
  key: "gateway",
  label: "Gateway",
  order: 20,
  modes: ["browser", "panel"],
  mount: draw,
});
