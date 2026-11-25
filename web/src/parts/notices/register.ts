// The notices above the screen (S-20.3, S-20.4, S-20.6): the note while
// waiting for Workshop, the one "not signed in" message, the banner while
// the Gateway cannot be reached, the restart notice (S-20.21, no close),
// and the red and green notices, each with a button that closes it.
// Everything is shown as text.

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "screen.top",
  modes: ["browser", "panel"],
  mount: draw,
});
