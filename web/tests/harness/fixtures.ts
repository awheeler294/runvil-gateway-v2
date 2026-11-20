// The browser tests' fixtures (R-72): a Gateway per test in its own
// temporary home, a stand-in Workshop when a test asks for one, and a guard
// that fails every test whose pages reach any host other than those two
// (PLAN-MVP2.md, "Browser tests"). Test titles start with the spec ID they
// cover, as Rust test names do (`s20_9_...`).

import { test as base, expect } from "@playwright/test";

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
  network: NetworkGuard;
  gateway: TestGateway;
  standIn: StandIn;
}

export const test = base.extend<Fixtures>({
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
