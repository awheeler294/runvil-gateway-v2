// The Discover screen (`#/discover`, "Add a model" in the title bar, S-20.7):
// searching Hugging Face through the Gateway, a repo's versions and their
// downloads (S-20.15 to S-20.18). It is opened by "＋ Add a model" on Local
// and returns there with "← Back" (the owner's answer to question 4); like
// the spec's Add a model screens it has no rail entry of its own, and the
// rail lights Local while it shows.

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/discover",
  title: "Add a model",
  back: "#/local",
  modes: ["browser", "panel"],
  render: draw,
});
