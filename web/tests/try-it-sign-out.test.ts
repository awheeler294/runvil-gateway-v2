// Try it and S-20.3 (src/core/api.ts `tryRoute`; decision 546): a 401
// answer to Try it is shown in Try it, and also signs the page out as
// S-20.3 says: the alert shows its words and the page asks for nothing
// more. Node's own test runner, with a stand-in for `fetch`.

import assert from "node:assert/strict";
import { test } from "node:test";

import { NOT_SIGNED_IN, connect, live, tryRoute } from "../src/core/api.ts";
import { type Shown, watch } from "../src/core/notices.ts";

/** What Try it's sender gave `fetch`: the address and the request's settings. */
interface Fetched {
  readonly address: string;
  readonly init: RequestInit;
}

/** Puts a stand-in for `fetch` answering `status` with `body`; gives what it was asked. */
function standInFetch(status: number, body: string, headers: Record<string, string> = {}): Fetched[] {
  const asked: Fetched[] = [];
  globalThis.fetch = (input: string | URL | Request, init?: RequestInit) => {
    asked.push({ address: String(input), init: init ?? {} });
    return Promise.resolve(new Response(status === 204 ? null : body, { status, headers }));
  };
  return asked;
}

test("s20_3_a_try_it_401_signs_the_page_out", async () => {
  const own = globalThis.fetch;
  let now: Shown | undefined;
  const unwatch = watch((shown) => {
    now = shown;
  });
  try {
    const asked = standInFetch(401, '{"error":{"message":"Missing API key."}}', { "content-type": "application/json" });
    connect("browser", () => Promise.resolve({ status: 200, body: "{}", contentType: "application/json" }));
    const signal = new AbortController().signal;
    const answer = await tryRoute("GET", "/admin/config", {}, signal);
    assert.equal(answer?.status, 401, "the answer is shown in Try it");
    assert.equal(live(), false, "the page asks for nothing more");
    assert.equal(now?.alert, NOT_SIGNED_IN);
    assert.equal(await tryRoute("GET", "/admin/config", {}, signal), undefined);
    assert.equal(asked.length, 1);
  } finally {
    unwatch();
    globalThis.fetch = own;
  }
});
