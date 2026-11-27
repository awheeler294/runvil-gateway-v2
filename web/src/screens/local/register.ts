// The Local screen (`#/local`): the models on this computer. It is Local in
// the rail and the title bar (the owner's answer to question 4), and the
// screen Workshop's panel opens. It lists the models from the Gateway, shows
// the selected one's details and loads and unloads them (S-20.9 to S-20.11).

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/local",
  title: "Local",
  menu: { label: "Local", icon: "▦", order: 10 },
  modes: ["browser", "panel"],
  render: draw,
});
