// The Security section of Settings (`#/settings/security`; decisions 615,
// 616 and 620), placed after Secrets as the owner's approved sketch has it
// (sketches/settings-secrets-security.html). In a browser and in Workshop's
// panel alike; turning the public address on is never offered in the panel
// (S-3.21, S-20.25), and is locked everywhere for now (decision 621).

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "settings",
  key: "security",
  label: "Security",
  order: 50,
  modes: ["browser", "panel"],
  mount: draw,
});
