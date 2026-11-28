// The Secrets section of Settings (`#/settings/secrets`, S-20.23), placed
// after Engines as the owner's approved sketch has it
// (sketches/settings-secrets-security.html, decision 620). In a browser and
// in Workshop's panel alike (S-20.29: the panel's calls go through the
// bridge, each staging with its revision in the address).

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerPart({
  slot: "settings",
  key: "secrets",
  label: "Secrets",
  order: 40,
  modes: ["browser", "panel"],
  mount: draw,
});
