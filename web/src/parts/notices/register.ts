// The notices above the screen (S-20.3, S-20.4, S-20.6): the note while
// waiting for Workshop, the one "not signed in" message, the banner while
// the Gateway cannot be reached, the restart notice (S-20.21, no close),
// and the red and green notices, each with a button that closes it.
// Everything is shown as text. Also above the API view on the `/docs` page
// (E-2.4, decision 521: S-20.3's words when it is not signed in).

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "screen.top",
  modes: ["browser", "panel"],
  alsoOnDocs: true,
  mount: draw,
});
