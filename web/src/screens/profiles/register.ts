// The Profiles screen (`#/profiles`, S-20.22; decisions 479, 533, 536 and
// 538): the profiles and the models each loads when the Gateway starts, as
// the owner's approved sketch sketches/profiles.html draws them. Its own
// rail item with the sketch's ☺ mark, between Remote and Logs (Local 10,
// Remote 20, Profiles 30, Logs 40, API 50, Settings 60). In a browser and
// in Workshop's panel alike: every call it makes is under `/admin/`.

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/profiles",
  title: "Profiles",
  menu: { label: "Profiles", icon: "☺", order: 30 },
  modes: ["browser", "panel"],
  render: draw,
});
