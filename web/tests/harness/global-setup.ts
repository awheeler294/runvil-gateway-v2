// Builds the Gateway and the `browser-gateway` starter once before the
// browser tests, so no test's time limit includes compiling.

import { buildProgram } from "./cargo.ts";

export default function globalSetup(): void {
  buildProgram("gateway", "runvil-gateway");
  buildProgram("gateway-conformance", "browser-gateway");
}
