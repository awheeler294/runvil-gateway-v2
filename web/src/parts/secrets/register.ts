// The API Keys section of Settings (`#/settings/api-keys`, S-20.23; named
// Secrets until the owner's decision 624, which changed only its name and
// address), placed after Engines as the owner's approved sketch has it
// (sketches/settings-secrets-security.html, decision 620). In a browser and
// in Workshop's panel alike (S-20.29: the panel's calls go through the
// bridge, each staging with its revision in the address).

import { registerPart } from "../../core/registry.ts";
import { draw } from "./draw.ts";
import { TITLE } from "./words.ts";

registerPart({
  slot: "settings",
  // `#/settings/api-keys` is this screen's address only (decision 624):
  // `/admin/api-keys` and `api-keys.toml` are Security's named keys, not
  // this screen, whose routes stay `/admin/secrets` and the others of S-20.23.
  key: "api-keys",
  label: TITLE,
  order: 40,
  modes: ["browser", "panel"],
  mount: draw,
});
