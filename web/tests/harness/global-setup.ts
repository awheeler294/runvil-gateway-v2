// Before the browser tests: stops at once if Chrome's alarm file or an
// earlier run's "unchecked" mark is there (chrome-profile.ts), builds the
// Gateway, the `browser-gateway` starter and the fake provider once (so no
// test's time limit includes compiling), and only then prepares the run's
// one Chrome profile, marks the run unchecked until it has been judged, and
// starts the run's one Chrome on it, here in the test runner's own process (fixtures.ts,
// `startRunChrome`). Chrome then runs for the whole run, and each test
// worker connects to it, a worker started after a failed test included;
// no worker ever starts Chrome. The test workers find the run's folder in
// RGW_CHROME_RUN, and Chrome's address in its profile.
//
// What this returns is the run's teardown, which Playwright calls once
// every worker has stopped (also after a failed test, or Ctrl+C once setup
// has returned; a Ctrl+C during setup leaves the "unchecked" mark, so the
// next run is refused): it closes Chrome (one that closed by itself mid-run
// is never marked closed cleanly) and only then judges the profile and
// removes it (`endRun`); on any doubt it writes web/CHROME-ALARM.txt, which stops every later run. Only
// when the run passes does its "unchecked" mark go. If this setup fails
// once Chrome may have started, it does the same before giving up, and
// Playwright then starts no test, so nothing starts Chrome again.

import { buildProgram } from "./cargo.ts";
import { endRun, refuseIfAlarm, startRun, waitForEndpoint } from "./chrome-profile.ts";
import { startRunChrome } from "./fixtures.ts";

export default async function globalSetup(): Promise<() => Promise<void>> {
  refuseIfAlarm();
  buildProgram("gateway", "runvil-gateway");
  buildProgram("gateway-conformance", "browser-gateway");
  buildProgram("gateway-fakes", "fake-provider");
  const run = startRun();
  process.env["RGW_CHROME_RUN"] = run.dir;
  let close: (() => Promise<void>) | undefined;
  try {
    close = await startRunChrome(run);
    await waitForEndpoint(run.profile);
  } catch (error) {
    try {
      await endRun(run, close);
    } catch (ending) {
      throw new Error(`Chrome could not be started for this run (${String(error)}); then ${String(ending)}`);
    }
    throw error;
  }
  let ended = false;
  return async () => {
    if (!ended) {
      ended = true;
      await endRun(run, close);
    }
  };
}
