// Small rules the fixtures and the harness's own browser tests use, kept
// apart from Playwright so Node's own test runner checks them without
// Chrome (checks.test.ts).

/**
 * The installed Google Chrome, started headless as the fixtures start it:
 * its user agent says "HeadlessChrome/<version>", which Playwright leaves as
 * it is.
 */
export const HEADLESS_CHROME = / HeadlessChrome\/\d+\./;

/** Why a test fails for the requests in `foreign` (to other hosts), or `undefined` when there were none. */
export function foreignProblem(foreign: readonly string[]): string | undefined {
  return foreign.length === 0
    ? undefined
    : `requests to hosts other than the Gateway and the stand-in: ${foreign.join(", ")}`;
}
