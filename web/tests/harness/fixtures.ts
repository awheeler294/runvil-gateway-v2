// The browser tests' fixtures (R-72): ONE Chrome per run, on the run's one
// prepared profile (chrome-profile.ts), shared by every test; a Gateway per
// test in its own temporary home; a stand-in Workshop when a test asks for
// one; and a guard that fails every test whose pages reach any host other
// than those two (PLAN-MVP2.md, "Browser tests"). Test titles start with
// the spec ID they cover, as Rust test names do (`s20_9_...`). This is the
// only file under web/tests that may use Playwright itself
// (`cargo xtask web-check`).

import { type BrowserContext, type Page, test as base, expect } from "@playwright/test";

import { ALARM_FILE, type ChromeRun, claimLaunch, markClosed, refuseIfAlarm, runAt } from "./chrome-profile.ts";
import { foreignProblem } from "./checks.ts";
import { type TestGateway, startGateway } from "./gateway.ts";
import { type StandIn, startStandIn } from "./standin.ts";
import { realHfOn, refusedModes } from "./switch.ts";

/** How long Chrome may take to close by itself before the close counts as doubtful. */
const CLOSE_LIMIT_MS = 20_000;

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

  // The run's one Chrome. It starts at most once per run: a second start
  // (a new worker after a failed test) is refused, and the config stops the
  // run at the first failure. If it does not close cleanly, global teardown
  // raises the alarm.
  chrome: [
    async ({ playwright }, use) => {
      refuseIfAlarm([ALARM_FILE]);
      const refused = refusedModes([], process.env);
      if (refused.length > 0) {
        throw new Error(`Chrome not started: ${refused.join(", ")} would open Playwright's inspector`);
      }
      const run = currentRun();
      claimLaunch(run);
      const context = await playwright.chromium.launchPersistentContext(run.profile, {
        channel: "chrome",
        headless: true,
        serviceWorkers: "block",
        handleSIGINT: false,
        viewport: { width: 1280, height: 720 },
        locale: "en-US",
        colorScheme: "light",
      });
      try {
        const shared: SharedChrome = { context, profile: run.profile, guard: { allowed: new Set(), foreign: [] } };
        await installGuard(shared);
        await use(shared);
      } finally {
        // Marked closed only when Chrome closed by itself, quickly; a close
        // that throws or is slow enough that Playwright may have killed it
        // leaves no mark, and global teardown raises the alarm. A Chrome
        // killed before saving also leaves our answer in place, which
        // global teardown treats as an alarm too (chrome-profile.ts).
        const started = Date.now();
        await context.close();
        if (Date.now() - started <= CLOSE_LIMIT_MS) {
          markClosed(run);
        }
      }
    },
    { scope: "worker", timeout: 60_000 },
  ],

  /** The run's prepared Chrome profile folder. */
  chromeProfile: async ({ chrome }, use) => {
    await use(chrome.profile);
  },

  // Each test gets the run's Chrome with nothing kept from the test before:
  // no cookies, no permissions, and only its own pages, closed afterwards.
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
    const gateway = await startGateway(testInfo.title, true);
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
