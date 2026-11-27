// The Logs screen (`#/logs`, S-20.36; decisions 479, 533 and 538; SPEC-
// QUESTIONS row 46 for the address): the Gateway's and its model servers'
// logs, as the owner's approved sketch sketches/logs.html draws them. Its
// own rail item with the sketch's ☰ mark, between Remote and API (Local
// 10, Remote 20, Profiles 30, Logs 40, API 50, Settings 60; Profiles is not
// built yet). Two tabs: Logs and Requests (the request monitor, S-21.21 to
// S-21.23). Inside Workshop's panel it shows one line (S-20.36).

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/logs",
  title: "Logs",
  menu: { label: "Logs", icon: "☰", order: 40 },
  modes: ["browser", "panel"],
  render: draw,
});
