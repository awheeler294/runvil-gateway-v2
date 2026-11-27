// The Model folders screen (`#/model-folders`, "Model folders" in the title
// bar, S-20.41; decisions 512 item 4 and 523): the folders where the owner
// already keeps model files. It is opened by "📁 Model folders" on Local
// and returns there with "← Back"; it has no rail entry of its own, and the
// rail lights Local while it shows. In a browser and in Workshop's panel.

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/model-folders",
  title: "Model folders",
  back: "#/local",
  modes: ["browser", "panel"],
  render: draw,
});
