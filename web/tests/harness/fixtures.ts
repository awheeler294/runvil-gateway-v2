// The browser tests' fixtures (R-72): a Gateway per test in its own
// temporary home, a stand-in Workshop when a test asks for one, and a guard
// that fails every test whose pages reach any host other than those two
// (PLAN-MVP2.md, "Browser tests"). Test titles start with the spec ID they
// cover, as Rust test names do (`s20_9_...`).

import { type BrowserContext, test as base, expect } from "@playwright/test";

import { checkProfile, makeProfile, raiseAlarm, refuseIfAlarm, removeProfile } from "./chrome-profile.ts";
import { type TestGateway, startGateway } from "./gateway.ts";
import { type StandIn, startStandIn } from "./standin.ts";

/** The network guard: which origins pages may reach, and what else they tried. */
export interface NetworkGuard {
  /** Lets pages reach `origin` (`http://127.0.0.1:<port>`). */
  allow(origin: string): void;
  /** Every request to another host, blocked before it left the browser. */
  readonly foreign: string[];
}

/** Whether `url` needs no network (`data:`, `blob:`, `about:`). */
function isLocalScheme(url: URL): boolean {
  return url.protocol === "data:" || url.protocol === "blob:" || url.protocol === "about:";
}

interface Fixtures {
  chromeProfile: string;
  network: NetworkGuard;
  gateway: TestGateway;
  standIn: StandIn;
}

export const test = base.extend<Fixtures>({
  // Playwright's own browser would start Chrome with a profile of its own,
  // which makes a failed Windows sign-in (chrome-profile.ts), so no test may
  // use it.
  browser: [
    async ({}, _use) => {
      throw new Error("no test may use `browser`: it would start Chrome on an unprepared profile; use `context`");
    },
    { scope: "worker" },
  ],

  /** This test's Chrome profile folder, prepared, checked and removed afterwards. */
  chromeProfile: async ({}, use) => {
    refuseIfAlarm();
    const dir = makeProfile();
    try {
      await use(dir);
    } finally {
      const problem = checkProfile(dir);
      try {
        removeProfile(dir);
      } finally {
        if (problem !== undefined) {
          raiseAlarm(problem);
        }
      }
    }
  },

  // Each test's own Chrome, started on its prepared profile (one Chrome per
  // test, so tests share nothing, as with Playwright's own contexts). The
  // settings Playwright would take from the config are set here.
  context: async ({ playwright, chromeProfile }, use) => {
    const context: BrowserContext = await playwright.chromium.launchPersistentContext(chromeProfile, {
      channel: "chrome",
      headless: true,
      serviceWorkers: "block",
      handleSIGINT: false,
    });
    try {
      await use(context);
    } finally {
      await context.close();
    }
  },

  network: [
    async ({ context }, use) => {
      const allowed = new Set<string>();
      const foreign: string[] = [];
      const permitted = (raw: string): boolean => {
        const url = new URL(raw);
        const origin = `${url.protocol.replace("ws", "http")}//${url.host}`;
        return isLocalScheme(url) || allowed.has(origin);
      };
      await context.route("**/*", async (route) => {
        const url = route.request().url();
        if (permitted(url)) {
          await route.fallback();
        } else {
          foreign.push(url);
          await route.abort("blockedbyclient");
        }
      });
      await context.routeWebSocket(/.*/, async (socket) => {
        if (permitted(socket.url())) {
          socket.connectToServer();
        } else {
          foreign.push(socket.url());
          await socket.close();
        }
      });
      await use({ allow: (origin) => allowed.add(origin), foreign });
      expect(foreign, "requests to hosts other than the Gateway and the stand-in").toEqual([]);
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
