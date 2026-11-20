// The downloads bar in the title bar (S-20.8), in a browser only: Workshop's
// panel shows no overall progress line of its own (S-20.4; the owner's
// answer to question 5). It comes before the hardware pills.

import { registerPart } from "../../core/registry.ts";
import { drawBar } from "./draw.ts";

registerPart({
  slot: "titlebar.right",
  modes: ["browser"],
  order: 5,
  mount: drawBar,
});
