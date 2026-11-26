// Add a model, Remote (`#/providers`, "Add a model" in the title bar,
// S-20.7, S-20.19): the providers of the Runvil cloud model sheet, their
// models, and (with 16.7) connecting them. It is opened from the Remote
// page, where the connections are listed too (decision 479), and "← Back"
// returns there (decisions 458 and 479); like the other Add a model screen
// it has no rail entry of its own.

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/providers",
  title: "Add a model",
  back: "#/remote",
  modes: ["browser", "panel"],
  render: draw,
});
