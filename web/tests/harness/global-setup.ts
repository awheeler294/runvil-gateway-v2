// Before the browser tests: stops at once if Chrome's alarm file or an
// earlier run's "unchecked" mark is there (chrome-profile.ts), builds the
// Gateway and the `browser-gateway` starter once (so no test's time limit
// includes compiling), and only then prepares the run's one Chrome profile
// and marks the run unchecked until global teardown has judged it. The
// test workers find the run's folder in RGW_CHROME_RUN.

import { buildProgram } from "./cargo.ts";
import { refuseIfAlarm, startRun } from "./chrome-profile.ts";

export default function globalSetup(): void {
  refuseIfAlarm();
  buildProgram("gateway", "runvil-gateway");
  buildProgram("gateway-conformance", "browser-gateway");
  process.env["RGW_CHROME_RUN"] = startRun().dir;
}
