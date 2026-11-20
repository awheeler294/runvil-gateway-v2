// The Local screen (`#/local`): the models on this computer. It is Local in
// the rail and the title bar (the owner's answer to question 4), and the
// screen Workshop's panel opens. Its list comes in sprint 5.

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/local",
  title: "Local",
  menu: { label: "Local", icon: "▦" },
  modes: ["browser", "panel"],
  render: draw,
});
