// The "changes not applied" bar (S-20.21), above every screen, in a browser
// and in Workshop's panel, under the notices (the owner's approved sketch,
// sketches/changes-not-applied-bar.html).

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "screen.top",
  modes: ["browser", "panel"],
  order: 10,
  mount: draw,
});
