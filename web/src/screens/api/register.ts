// The API screen (`#/api`, decisions 512, 522 and 533): every route this
// Gateway answers and every setting it reads, described from its own code
// (E-2.4), as the owner's approved sketch sketches/settings-api.html draws
// it. Its own rail item, between Logs and Settings (decision 533: Local 10,
// Remote 20, Profiles 30, Logs 40, API 50, Settings 60), with the `{}` mark
// of the sketch sketches/api-try-it.html; until 16.48 it was a section of
// Settings. Inside Workshop's panel it shows one line (C-8.4). The same view
// is the whole `/docs` page (decisions 512 and 520).

import { registerScreen } from "../../core/registry.ts";
import { draw } from "./draw.ts";

registerScreen({
  hash: "#/api",
  title: "API",
  menu: { label: "API", icon: "{}", order: 50 },
  modes: ["browser", "panel"],
  alsoOnDocs: true,
  render: draw,
});
