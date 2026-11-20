// After the browser tests, once every worker (and so the run's one Chrome)
// has stopped: judges the run's Chrome profile and removes it; on any doubt
// it writes web/CHROME-ALARM.txt, which stops every later run
// (chrome-profile.ts). Only when the run passes does its "unchecked" mark go.

import { finishRun, runAt } from "./chrome-profile.ts";

export default function globalTeardown(): void {
  const dir = process.env["RGW_CHROME_RUN"];
  if (dir !== undefined && dir !== "") {
    finishRun(runAt(dir));
  }
}
