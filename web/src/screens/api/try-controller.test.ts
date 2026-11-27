// Try it under an opened route (try-controller.ts; E-2.4; decisions 537,
// 540 and 551): opened only on a reading route with Try it, its boxes
// filled from the route's examples, with the sign-in pill; typing draws
// nothing; one request at a time, its answer shown, Copy then "Copied";
// Close stops a request on its way and drops its late answer; Send rests
// while an address box is empty. The screen's side (closing it when the
// route, the filter or the screen changes; none in Workshop's panel) is in
// controller.test.ts. Node's own test runner.

import assert from "node:assert/strict";
import { mock, test } from "node:test";

import { NOT_SENT, TIME_LIMIT_MS, type TryDeps, type TrySession, timedOut, trySession } from "./try-controller.ts";

type Row = Parameters<TrySession["open"]>[0];
type Raw = NonNullable<Awaited<ReturnType<TryDeps["send"]>>>;

/** A route row with `extra` over a reading route that takes a model's name in its address. */
function row(extra: Partial<Row> = {}): Row {
  return {
    key: "GET /v1/models/{id}",
    method: "GET",
    path: "/v1/models/{id}",
    name: "get_model",
    group: "Models",
    description: "Gives one model.",
    signIn: "keyless-here",
    marks: [],
    parameters: [],
    request: null,
    answers: [],
    tryIt: { offered: true, kind: "reading" },
    boxes: [
      { id: "path:id", name: "id", place: "path", required: true, help: "", value: "Qwen/Qwen3-8B-GGUF:Q4_K_M", secret: false },
      { id: "header:X-Runvil-HF-Token", name: "X-Runvil-HF-Token", place: "header", required: false, help: "", value: "", secret: true },
    ],
    ...extra,
  };
}

/** One request Try it sent, with how to answer it. */
interface Sent {
  readonly method: string;
  readonly address: string;
  readonly headers: Readonly<Record<string, string>>;
  readonly signal: AbortSignal;
  answer(raw: Raw | undefined): Promise<void>;
}

/** Try it with fake calls; what it sent, copied and how often it drew. */
function session() {
  const sent: Sent[] = [];
  const copied: string[] = [];
  let signedIn = true;
  let draws = 0;
  const deps: TryDeps = {
    send(method, address, headers, signal) {
      return new Promise((resolve) => {
        sent.push({
          method,
          address,
          headers,
          signal,
          answer: async (raw) => {
            resolve(raw);
            await new Promise((done) => setTimeout(done, 0));
          },
        });
      });
    },
    copy: (text) => void copied.push(text),
    signedIn: () => signedIn,
  };
  const tryIt = trySession(deps, () => {
    draws += 1;
  });
  return {
    tryIt,
    sent,
    copied,
    draws: () => draws,
    signOut: () => {
      signedIn = false;
    },
  };
}

const OK: Raw = { status: 200, body: '{"id":"x"}', contentType: "application/json", etag: null, ms: 9, bytes: 10 };

test("e2_4_try_it_opens_on_a_reading_route_filled_from_its_examples", () => {
  const { tryIt, draws, signOut } = session();
  assert.equal(tryIt.view(), null);
  tryIt.open(row());
  const view = tryIt.view();
  assert.ok(view !== null);
  assert.equal(view.key, "GET /v1/models/{id}");
  assert.equal(view.pill, "signed-in");
  // The key header has no value to type.
  assert.deepEqual(view.values, { "path:id": "Qwen/Qwen3-8B-GGUF:Q4_K_M" });
  assert.equal(view.address, "/v1/models/Qwen/Qwen3-8B-GGUF%3AQ4_K_M");
  assert.equal(view.ready, true);
  assert.equal(view.sending, false);
  assert.equal(view.answer, null);
  assert.equal(view.copied, false);
  // Typing draws nothing (the box keeps its focus); a key header cannot be typed into.
  tryIt.type("path:id", "a/b");
  tryIt.type("header:X-Runvil-HF-Token", "hf_typed");
  assert.equal(draws(), 0);
  assert.deepEqual(tryIt.view()?.values, { "path:id": "a/b" });
  assert.equal(tryIt.view()?.address, "/v1/models/a/b");
  // The pill: no sign-in needed, or not signed in.
  tryIt.open(row({ signIn: "open" }));
  assert.equal(tryIt.view()?.pill, "open");
  signOut();
  tryIt.open(row());
  assert.equal(tryIt.view()?.pill, "signed-out");
});

test("e2_4_try_it_changing_routes_and_routes_without_it_do_not_open", () => {
  const { tryIt } = session();
  for (const tryItFor of [
    { offered: true, kind: "ask" },
    { offered: true, kind: "red" },
    { offered: true, kind: "light" },
    { offered: false, reason: "No Try it here." },
  ] as const) {
    tryIt.open(row({ method: "PUT", tryIt: tryItFor }));
    assert.equal(tryIt.view(), null, JSON.stringify(tryItFor));
  }
});

test("e2_4_try_it_one_request_at_a_time_and_close_stops_it", async () => {
  const { tryIt, sent, copied, draws } = session();
  tryIt.open(row());
  tryIt.type("path:id", "unsloth/Qwen3-8B-GGUF");
  tryIt.send();
  assert.equal(tryIt.view()?.sending, true, "Sending…");
  assert.equal(draws(), 1);
  // Send rests while one is on its way.
  tryIt.send();
  assert.equal(sent.length, 1);
  assert.equal(sent[0]?.method, "GET");
  assert.equal(sent[0]?.address, "/v1/models/unsloth/Qwen3-8B-GGUF");
  assert.deepEqual(sent[0]?.headers, {}, "never the key header");
  await sent[0]?.answer(OK);
  assert.equal(tryIt.view()?.sending, false);
  assert.equal(tryIt.view()?.answer?.status, "200 OK");
  assert.equal(tryIt.view()?.answer?.body, '{\n  "id": "x"\n}');
  // Copy copies the body shown, then says "Copied".
  tryIt.copy();
  assert.deepEqual(copied, ['{\n  "id": "x"\n}']);
  assert.equal(tryIt.view()?.copied, true);
  // A request that was not sent (the page is not signed in): a plain line says so.
  tryIt.send();
  assert.equal(tryIt.view()?.answer, null, "the last answer goes while sending");
  assert.equal(tryIt.view()?.copied, false);
  await sent[1]?.answer(undefined);
  assert.equal(tryIt.view()?.sending, false);
  assert.equal(tryIt.view()?.answer, null);
  assert.equal(tryIt.view()?.line, NOT_SENT);
  assert.equal(NOT_SENT, "Not sent: this page isn't signed in to the Gateway. Open Settings again from the tray, then try again.");
  // Close stops the wait; its late answer is dropped and nothing is drawn.
  tryIt.send();
  assert.equal(tryIt.view()?.line, null, "the line goes while sending");
  assert.equal(sent.length, 3);
  tryIt.close();
  assert.equal(sent[2]?.signal.aborted, true);
  assert.equal(tryIt.view(), null);
  const before = draws();
  await sent[2]?.answer(OK);
  assert.equal(draws(), before);
  assert.equal(tryIt.view(), null);
  // Opening another route stops it too.
  tryIt.open(row());
  tryIt.send();
  tryIt.open(row({ key: "GET /health", path: "/health", boxes: [] }));
  assert.equal(sent[3]?.signal.aborted, true);
  assert.equal(tryIt.view()?.address, "/health");
  // An empty address box, or a part that would step to another route: Send rests.
  tryIt.open(row());
  for (const value of [" ", "../../admin/config"]) {
    tryIt.type("path:id", value);
    assert.equal(tryIt.view()?.ready, false, value);
    tryIt.send();
  }
  assert.equal(sent.length, 4);
  tryIt.close();
});

test("e2_4_try_it_stops_waiting_after_its_time_limit", async () => {
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const { tryIt, sent, draws } = session();
    tryIt.open(row());
    tryIt.send();
    assert.equal(TIME_LIMIT_MS, 30_000);
    mock.timers.tick(TIME_LIMIT_MS - 1);
    assert.equal(tryIt.view()?.sending, true);
    assert.equal(sent[0]?.signal.aborted, false);
    const before = draws();
    mock.timers.tick(1);
    assert.equal(sent[0]?.signal.aborted, true, "the request is stopped");
    assert.equal(tryIt.view()?.sending, false);
    assert.equal(tryIt.view()?.line, timedOut());
    assert.equal(timedOut(), "No answer within 30 s: Try it stopped waiting.");
    assert.equal(draws(), before + 1);
    // Its late answer is dropped; Send works again. (The fake's own wait is on the mocked clock.)
    const late = sent[0]?.answer(OK);
    mock.timers.tick(1);
    await late;
    assert.equal(tryIt.view()?.answer, null);
    tryIt.send();
    assert.equal(sent.length, 2);
    // An answer in time clears the time limit.
    const inTime = sent[1]?.answer(OK);
    mock.timers.tick(1);
    await inTime;
    mock.timers.tick(TIME_LIMIT_MS);
    assert.equal(tryIt.view()?.answer?.status, "200 OK");
    assert.equal(tryIt.view()?.line, null);
    tryIt.close();
  } finally {
    mock.timers.reset();
  }
});
