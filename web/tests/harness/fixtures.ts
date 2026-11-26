// The browser tests' fixtures (R-72): ONE Chrome per run, on the run's one
// prepared profile (chrome-profile.ts), shared by every test; a Gateway per
// test in its own temporary home; a stand-in Workshop when a test asks for
// one; and a guard that fails every test whose pages reach any host other
// than those two (PLAN-MVP2.md, "Browser tests"). Test titles start with
// the spec ID they cover, as Rust test names do (`s20_9_...`). This is the
// only file under web/tests that may use Playwright itself
// (`cargo xtask web-check`).
//
// Since 2026-11-21 a run goes on past a failing test (KNOWN-PROBLEMS.md,
// "The owner's standing order"). Playwright starts a new worker after every
// failed test, so the run's Chrome is started by global setup instead, in
// the test runner's own process (`startRunChrome`), and each worker only
// connects to it (the `chrome` fixture): a new worker connects again, and
// no worker ever starts Chrome.

import { type BrowserContext, type Page, test as base, chromium, expect } from "@playwright/test";

import { ALARM_FILE, type ChromeRun, claimLaunch, closerFor, readEndpoint, refuseIfAlarm, runAt } from "./chrome-profile.ts";
import { HEADLESS_CHROME, foreignProblem } from "./checks.ts";
import { type TestGateway, startGateway } from "./gateway.ts";
import { type StandIn, startStandIn } from "./standin.ts";
import { checkSwitch, realHfOn, refusedModes } from "./switch.ts";

/**
 * The page script with which Playwright's `serviceWorkers: "block"` stops
 * service workers, added again by each worker's connection.
 */
const NO_SERVICE_WORKERS =
  "if (self.ServiceWorkerContainer) ServiceWorkerContainer.prototype.register = async () => { console.warn('Service Worker registration blocked'); };";

/**
 * Starts the run's one Chrome, once, from global setup (global-setup.ts),
 * in the test runner's own process, which keeps it for the whole run; it
 * returns how to close it, which the run's teardown does once every worker
 * has stopped (chrome-profile.ts, `endRun`). It refuses before Chrome
 * starts unless the run is switched on (switch.ts), and while the alarm
 * file exists or a mode that opens Playwright's inspector is asked for. A
 * second start in the same run is refused (`claimLaunch`).
 *
 * Chrome is started as it always was: the installed Google Chrome, headless,
 * service workers blocked, on the run's prepared profile. The one addition
 * is `--remote-debugging-port=0`: Chrome then also listens on 127.0.0.1
 * only, on a port Windows picks, and writes it into the profile
 * (`readEndpoint`), so the test workers connect to this Chrome instead of
 * starting their own.
 */
export async function startRunChrome(run: ChromeRun): Promise<() => Promise<void>> {
  refuseIfAlarm([ALARM_FILE]);
  checkSwitch(process.argv, process.env);
  claimLaunch(run);
  const context = await chromium.launchPersistentContext(run.profile, {
    channel: "chrome",
    headless: true,
    serviceWorkers: "block",
    handleSIGINT: false,
    viewport: { width: 1280, height: 720 },
    locale: "en-US",
    colorScheme: "light",
    args: ["--remote-debugging-port=0"],
    timeout: 60_000,
  });
  return closerFor(context);
}

/** The network guard: which origins pages may reach, and what else they tried. */
export interface NetworkGuard {
  /** Lets pages reach `origin` (`http://127.0.0.1:<port>`). */
  allow(origin: string): void;
  /** Every request to another host, blocked before it left the browser. */
  readonly foreign: string[];
}

/** The run's one Chrome and the guard's current test. */
interface SharedChrome {
  readonly context: BrowserContext;
  readonly profile: string;
  /** The guard for the test now running. */
  guard: { allowed: Set<string>; foreign: string[] };
}

/** Whether `url` needs no network (`data:`, `blob:`, `about:`). */
function isLocalScheme(url: URL): boolean {
  return url.protocol === "data:" || url.protocol === "blob:" || url.protocol === "about:";
}

/** The run global setup made (its folder is passed to the test workers in the environment). */
function currentRun(): ChromeRun {
  const dir = process.env["RGW_CHROME_RUN"];
  if (dir === undefined || dir === "") {
    throw new Error("no prepared Chrome profile: the browser tests run only through global setup (`npm test`)");
  }
  return runAt(dir);
}

/** Blocks, and records in the current test's guard, every request to a host it does not allow. */
async function installGuard(shared: SharedChrome): Promise<void> {
  const permitted = (raw: string): boolean => {
    const url = new URL(raw);
    const origin = `${url.protocol.replace("ws", "http")}//${url.host}`;
    return isLocalScheme(url) || shared.guard.allowed.has(origin);
  };
  await shared.context.route("**/*", async (route) => {
    const url = route.request().url();
    if (permitted(url)) {
      await route.fallback();
    } else {
      shared.guard.foreign.push(url);
      await route.abort("blockedbyclient");
    }
  });
  await shared.context.routeWebSocket(/.*/, async (socket) => {
    if (permitted(socket.url())) {
      socket.connectToServer();
    } else {
      shared.guard.foreign.push(socket.url());
      await socket.close();
    }
  });
}

interface WorkerFixtures {
  chrome: SharedChrome;
}

interface Fixtures {
  chromeProfile: string;
  network: NetworkGuard;
  gateway: TestGateway;
  realHfGateway: TestGateway;
  providerGateway: TestGateway;
  standIn: StandIn;
}

export const test = base.extend<Fixtures, WorkerFixtures>({
  // Playwright's own browser would start Chrome with a profile of its own,
  // which makes a failed Windows sign-in (chrome-profile.ts), so no test may
  // use it.
  browser: [
    async ({}, _use) => {
      throw new Error("no test may use `browser`: it would start Chrome on an unprepared profile; use `context`");
    },
    { scope: "worker" },
  ],

  // The run's one Chrome, started by global setup (`startRunChrome`). Each
  // worker, a new one after a failed test included, only connects to it at
  // the address Chrome wrote into the run's profile (127.0.0.1 only), uses
  // its one existing context, the one Chrome was started with (its
  // viewport, language and colour scheme are applied by global setup's own
  // connection; harness.spec.ts checks them), and installs its own network
  // guard. At the end only this worker's connection closes: Chrome runs on
  // for the next worker, and the run's teardown closes it once and then
  // judges the profile. If Chrome is not there, the worker fails; it never
  // starts one.
  chrome: [
    async ({ playwright }, use) => {
      refuseIfAlarm([ALARM_FILE]);
      const refused = refusedModes([], process.env);
      if (refused.length > 0) {
        throw new Error(`Chrome not used: ${refused.join(", ")} would open Playwright's inspector`);
      }
      const run = currentRun();
      const endpoint = readEndpoint(run.profile);
      if (endpoint === undefined) {
        throw new Error(
          `the run's Chrome is not running (no debugging address in ${run.profile}); a test worker never starts Chrome itself`,
        );
      }
      const connection = await playwright.chromium.connectOverCDP(endpoint, { timeout: 30_000 });
      try {
        const session = await connection.newBrowserCDPSession();
        const { userAgent } = await session.send("Browser.getVersion");
        await session.detach();
        if (!HEADLESS_CHROME.test(userAgent)) {
          throw new Error(`the Chrome at ${endpoint} is not the run's headless Chrome (${userAgent})`);
        }
        const [context, ...others] = connection.contexts();
        if (context === undefined || others.length > 0) {
          throw new Error(`the run's Chrome should have exactly its one context, not ${connection.contexts().length}`);
        }
        await context.addInitScript(NO_SERVICE_WORKERS);
        const shared: SharedChrome = { context, profile: run.profile, guard: { allowed: new Set(), foreign: [] } };
        await installGuard(shared);
        await use(shared);
      } finally {
        // Ends this worker's connection only (Playwright's `close` of a
        // connected Chrome disconnects; it does not close Chrome).
        await connection.close();
      }
    },
    { scope: "worker", timeout: 60_000 },
  ],

  /** The run's prepared Chrome profile folder. */
  chromeProfile: async ({ chrome }, use) => {
    await use(chrome.profile);
  },

  // Each test gets the run's Chrome with nothing kept from the test before:
  // no cookies, no permissions, and only its own pages, closed afterwards
  // (also when the test failed, before its worker goes).
  context: async ({ chrome }, use) => {
    await chrome.context.clearCookies();
    await chrome.context.clearPermissions();
    const before = new Set(chrome.context.pages());
    await use(chrome.context);
    for (const page of chrome.context.pages()) {
      if (!before.has(page)) {
        await page.close();
      }
    }
    await chrome.context.clearCookies();
  },

  page: async ({ context }, use) => {
    const page: Page = await context.newPage();
    await use(page);
  },

  network: [
    async ({ chrome }, use) => {
      const guard = { allowed: new Set<string>(), foreign: [] as string[] };
      chrome.guard = guard;
      await use({ allow: (origin) => guard.allowed.add(origin), foreign: guard.foreign });
      const problem = foreignProblem(guard.foreign);
      if (problem !== undefined) {
        throw new Error(problem);
      }
    },
    { auto: true },
  ],

  gateway: async ({ network }, use, testInfo) => {
    const gateway = await startGateway(testInfo.title);
    network.allow(gateway.origin);
    try {
      await use(gateway);
    } finally {
      await gateway.stop();
    }
  },

  // A Gateway whose settings name the real Hugging Face, for the one test
  // that downloads from it (real-hf.spec.ts). It is refused without its
  // one-run switch (switch.ts); its downloads go into the test folder,
  // removed and checked gone when it stops. The page still reaches only
  // the Gateway: Hugging Face is reached by the Gateway, not by Chrome.
  realHfGateway: async ({ network }, use, testInfo) => {
    if (!realHfOn(process.env)) {
      throw new Error("the real Hugging Face test runs only in a run started with `node test.ts --owner-approved --real-hf` (switch.ts)");
    }
    const gateway = await startGateway(testInfo.title, { realHf: true });
    network.allow(gateway.origin);
    try {
      await use(gateway);
    } finally {
      await gateway.stop();
    }
  },

  // A Gateway with the fake OpenAI-style provider (gateway.ts,
  // `FakeProvider`), for the end-to-end test of connecting on the page
  // (end-to-end.spec.ts). The page still reaches only the Gateway: the fake
  // provider is reached by the Gateway, not by Chrome.
  providerGateway: async ({ network }, use, testInfo) => {
    const gateway = await startGateway(testInfo.title, { fakeProvider: true });
    network.allow(gateway.origin);
    try {
      await use(gateway);
    } finally {
      await gateway.stop();
    }
  },

  standIn: async ({ gateway, network }, use) => {
    const standIn = await startStandIn(gateway);
    network.allow(standIn.origin);
    try {
      await use(standIn);
    } finally {
      await standIn.close();
    }
  },
});

export { expect };
