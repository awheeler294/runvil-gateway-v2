// The Remote page (`#/remote`, S-20.7, S-20.14): the online models in
// effect and the connections they come through (decision 479), Remote in
// the rail with the approved sketch's ☁ (decision 480). Its "＋ Add a
// model" opens Add a model, Remote (`#/providers`), whose "← Back"
// returns here.

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/remote",
  title: "Remote",
  menu: { label: "Remote", icon: "☁", order: 20 },
  modes: ["browser", "panel"],
  render: draw,
});
