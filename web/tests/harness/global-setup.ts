// Before the browser tests: stops at once if Chrome's alarm file is there
// (chrome-profile.ts), then builds the Gateway and the `browser-gateway`
// starter once, so no test's time limit includes compiling.

import { buildProgram } from "./cargo.ts";
import { refuseIfAlarm } from "./chrome-profile.ts";

export default function globalSetup(): void {
  refuseIfAlarm();
  buildProgram("gateway", "runvil-gateway");
  buildProgram("gateway-conformance", "browser-gateway");
}
