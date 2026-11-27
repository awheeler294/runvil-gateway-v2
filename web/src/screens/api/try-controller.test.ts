// Try it under an opened route (try-controller.ts; E-2.4; decisions 537,
// 540 and 551): opened only on a reading route with Try it, its boxes
// filled from the route's examples, with the sign-in pill; typing draws
// nothing; one request at a time, its answer shown, Copy then "Copied";
// Close stops a request on its way and drops its late answer; Send rests
// while an address box is empty. The screen's side (closing it when the
// route, the filter or the screen changes; none in Workshop's panel) is in
// controller.test.ts. Since 17.2, changing routes asked first; since 17.3,
// POSTs that change no settings (the request on its way: try-send.test.ts).
// Node's own test runner.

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
    body: null,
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
    revision: () => Promise.resolve(undefined),
    changed: () => undefined,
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

test("e2_4_try_it_routes_without_it_do_not_open", () => {
  // Changing routes open since 17.2, light ones since 17.3 (try-light.test.ts); a route with none never does.
  const { tryIt } = session();
  tryIt.open(row({ method: "PUT", tryIt: { offered: false, reason: "No Try it here." } }));
  assert.equal(tryIt.view(), null);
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

/** The body box's id among the values (try-request.ts BODY_ID). */
const BODY = "body";

const PATCH_BODY = '{\n  "log_level": "debug",\n  "api_key": "***"\n}';

/** `PATCH /admin/settings/{section}`, with `extra`. */
function changeRow(extra: Partial<Row> = {}): Row {
  return {
    key: "PATCH /admin/settings/{section}",
    method: "PATCH",
    path: "/admin/settings/{section}",
    name: "update_settings_section",
    group: "Settings",
    description: "Stages a change to some settings of one section. More.",
    signIn: "key",
    marks: [{ words: "Waits for Apply", code: "", kind: "staged" }],
    parameters: [],
    request: null,
    answers: [],
    tryIt: { offered: true, kind: "ask" },
    boxes: [
      { id: "path:section", name: "section", place: "path", required: true, help: "", value: "server", secret: false },
      { id: "query:revision", name: "revision", place: "query", required: false, help: "", value: "", secret: false },
      { id: "query:dry_run", name: "dry_run", place: "query", required: false, help: "", value: "", secret: false },
      { id: "header:If-Match", name: "If-Match", place: "header", required: false, help: "", value: "", secret: false },
    ],
    body: { example: PATCH_BODY, writeOnly: ["api_key"], whole: false },
    ...extra,
  };
}

/** One request sent, with how to answer it. */
interface ChangeSent {
  readonly method: string;
  readonly address: string;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: string | null;
  readonly writeOnly: readonly string[];
  answer(raw: Raw | undefined): Promise<void>;
}

/** Try it with fake calls at `place`; what it sent, the revisions read and the changes bar's asks. */
function changeSession(place: "screen" | "docs" = "screen") {
  const sent: ChangeSent[] = [];
  let reads = 0;
  let revision = "3f2a";
  let changed = 0;
  let draws = 0;
  const deps: TryDeps = {
    send(method, address, headers, _signal, body = null, writeOnly = []) {
      return new Promise((resolve) => {
        const answer = async (raw: Raw | undefined) => {
          resolve(raw);
          await new Promise((done) => setTimeout(done, 0));
        };
        sent.push({ method, address, headers, body, writeOnly, answer });
      });
    },
    copy: () => undefined,
    signedIn: () => true,
    revision() {
      reads += 1;
      return Promise.resolve(revision);
    },
    changed() {
      changed += 1;
    },
  };
  const tryIt = trySession(
    deps,
    () => {
      draws += 1;
    },
    place,
  );
  return {
    tryIt,
    sent,
    reads: () => reads,
    changed: () => changed,
    draws: () => draws,
    setRevision: (now: string) => {
      revision = now;
    },
  };
}

/** Lets the revision's read come back. */
const settle = () => new Promise((done) => setTimeout(done, 0));

const STAGED: Raw = { status: 200, body: '{"staged":["x"],"revision":"8c1d"}', contentType: "application/json", etag: '"8c1d"', ms: 5, bytes: 34 };

test("e2_4_try_it_changing_routes_ask_first_and_red_for_destructive", async () => {
  const { tryIt, sent } = changeSession();
  tryIt.open(changeRow());
  await settle();
  const view = tryIt.view();
  assert.equal(view?.kind, "ask");
  assert.equal(view?.values[BODY], PATCH_BODY, "the body box starts from the example");
  assert.equal(view?.confirm, null);
  // Send… asks first; nothing is sent yet.
  tryIt.send();
  assert.equal(sent.length, 0);
  const sure = tryIt.view()?.confirm;
  assert.ok(sure !== null && sure !== undefined);
  assert.equal(sure.red, false);
  assert.equal(sure.yes, "Yes, send it");
  assert.ok(sure.words.startsWith('This stages a change to your [server] settings: log_level becomes "debug"; api_key keeps its current key.'), sure.words);
  assert.equal(sure.request, `PATCH /admin/settings/server?revision=3f2a\nContent-Type: application/json\nCookie: (this page's sign-in, not shown)\n\n${PATCH_BODY}`);
  // Cancel sends nothing.
  tryIt.cancel();
  assert.equal(tryIt.view()?.confirm, null);
  assert.equal(sent.length, 0);
  // Yes sends exactly what was shown: typing, Read again and a late revision read change nothing while it is open.
  const { tryIt: late, sent: lateSent, setRevision } = changeSession();
  late.open(changeRow());
  late.send();
  const shown = late.view()?.confirm;
  setRevision("9999");
  await settle();
  late.type(BODY, '{"log_level":"trace"}');
  late.type("query:revision", "typed");
  late.reread();
  await settle();
  assert.equal(late.view()?.confirm, shown);
  assert.equal(late.view()?.values[BODY], PATCH_BODY);
  late.yes();
  assert.deepEqual([lateSent[0]?.address, lateSent[0]?.body], ["/admin/settings/server", PATCH_BODY]);
  assert.ok(shown?.request.startsWith("PATCH /admin/settings/server\n"), shown?.request ?? "no question");
  tryIt.send();
  tryIt.yes();
  assert.equal(tryIt.view()?.confirm, null);
  assert.equal(sent.length, 1);
  assert.deepEqual([sent[0]?.method, sent[0]?.address, sent[0]?.body], ["PATCH", "/admin/settings/server?revision=3f2a", PATCH_BODY]);
  assert.deepEqual(sent[0]?.writeOnly, ["api_key"], "the sender checks the description's writeOnly names too");
  assert.deepEqual(sent[0]?.headers, {});
  assert.equal(tryIt.view()?.sending, true);
  // Yes again with no question open sends nothing more.
  tryIt.yes();
  assert.equal(sent.length, 1);
  await sent[0]?.answer(STAGED);
  // A red route: the red question.
  tryIt.open(changeRow({ key: "POST /admin/config-apply", method: "POST", path: "/admin/config-apply", tryIt: { offered: true, kind: "red" }, body: null, boxes: [] }));
  tryIt.send();
  assert.equal(tryIt.view()?.confirm?.red, true);
  assert.equal(tryIt.view()?.confirm?.yes, "Yes, apply now");
  // Close closes the question too.
  tryIt.close();
  assert.equal(tryIt.view(), null);
  assert.equal(sent.length, 1);
});

test("e2_4_s2_12_try_it_never_sends_a_typed_key", async () => {
  const { tryIt, sent } = changeSession();
  tryIt.open(changeRow());
  await settle();
  for (const [typed, where] of [
    ['{"api_key":"sk-proj-typed"}', "/api_key"],
    ['{"api_key":"***","api_key":"sk-proj-typed"}', "/api_key"],
    ['{"headers":{"X-Team":"research"}}', "/headers/X-Team"],
    ['{"nested":{"hf_token":"hf_typed"}}', "/nested/hf_token"],
  ] as const) {
    tryIt.type(BODY, typed);
    tryIt.send();
    assert.equal(tryIt.view()?.confirm, null, typed);
    assert.equal(
      tryIt.view()?.line,
      `Not sent: ${where} looks like a key. Keys are never typed here: leave it as "***" to keep the current key, or change keys elsewhere on this page.`,
    );
    // Not with a dry run either.
    tryIt.type("query:dry_run", "true");
    tryIt.send();
    tryIt.type("query:dry_run", "");
  }
  assert.equal(sent.length, 0);
  // A body that is not JSON yet: Send rests, with the reason.
  tryIt.type(BODY, '{"log_level":');
  assert.equal(tryIt.view()?.ready, false);
  assert.ok(tryIt.view()?.bodyError?.startsWith("This is not valid JSON yet: "));
  tryIt.send();
  assert.equal(tryIt.view()?.confirm, null);
  // Back to the example: the line goes, and it can be sent.
  tryIt.resetBody();
  assert.equal(tryIt.view()?.values[BODY], PATCH_BODY);
  assert.equal(tryIt.view()?.line, null);
  assert.equal(tryIt.view()?.bodyError, null);
  tryIt.send();
  tryIt.yes();
  assert.equal(sent.length, 1);
  assert.equal(sent[0]?.body, PATCH_BODY);
});

test("e2_4_try_it_dry_run_skips_are_you_sure", async () => {
  const { tryIt, sent, changed } = changeSession();
  tryIt.open(changeRow());
  await settle();
  assert.equal(tryIt.view()?.dry, false);
  tryIt.type("query:dry_run", "true");
  assert.equal(tryIt.view()?.dry, true);
  assert.equal(tryIt.view()?.address, "/admin/settings/server?revision=3f2a&dry_run=true");
  tryIt.send();
  assert.equal(tryIt.view()?.confirm, null);
  assert.equal(sent.length, 1);
  assert.equal(sent[0]?.address, "/admin/settings/server?revision=3f2a&dry_run=true");
  await sent[0]?.answer(STAGED);
  assert.equal(tryIt.view()?.answer?.why?.words, "Dry run: nothing was changed. This is what the review would show.");
  assert.equal(changed(), 0, "a dry run changes nothing");
});

test("e2_4_try_it_revision_filled_and_read_again", async () => {
  const { tryIt, sent, reads, setRevision } = changeSession();
  tryIt.open(changeRow());
  // Filled from the page's read when Try it opens (decision 547).
  assert.equal(reads(), 1);
  await settle();
  assert.equal(tryIt.view()?.values["query:revision"], "3f2a");
  // Read again: read once more, and the answer shown goes.
  tryIt.type("query:dry_run", "true");
  tryIt.send();
  await sent[0]?.answer({ status: 412, body: "{}", contentType: "application/json", etag: null, ms: 1, bytes: 2 });
  assert.equal(tryIt.view()?.answer?.why?.link?.label, "Read again");
  setRevision("8c1d");
  tryIt.reread();
  await settle();
  assert.equal(reads(), 2);
  assert.equal(tryIt.view()?.values["query:revision"], "8c1d");
  assert.equal(tryIt.view()?.answer, null);
  // A revision typed before the read comes back is kept.
  tryIt.open(changeRow());
  tryIt.type("query:revision", "mine");
  await settle();
  assert.equal(tryIt.view()?.values["query:revision"], "mine");
  // A late read for a route closed since is dropped.
  tryIt.open(changeRow());
  tryIt.close();
  await settle();
  assert.equal(tryIt.view(), null);
  // A route with no revision box reads nothing.
  const before = reads();
  tryIt.open(changeRow({ boxes: [] }));
  assert.equal(reads(), before);
});

test("e2_4_try_it_posts_that_change_no_settings_open_and_ask_lightly", async () => {
  // Milestone 17.3 (decision 537, rules 5 and 6); the changes bar and the time limits: try-send.test.ts.
  const { tryIt, sent, changed } = changeSession();
  const chat = '{\n  "model": "m",\n  "messages": [],\n  "stream": false\n}';
  const body = { example: chat, writeOnly: [], whole: true };
  tryIt.open(changeRow({ key: "POST /v1/chat/completions", method: "POST", path: "/v1/chat/completions", marks: [], tryIt: { offered: true, kind: "light" }, boxes: [], body }));
  assert.equal(tryIt.view()?.kind, "light");
  // "stream": true: its line, never asked about nor sent.
  tryIt.type(BODY, '{"model":"m","messages":[],"stream":true}');
  tryIt.send();
  assert.deepEqual([tryIt.view()?.confirm, tryIt.view()?.line], [null, "Chats are sent whole here: set stream to false."]);
  // No stream: the lighter question (no red) shows "stream": false added; Cancel sends nothing.
  tryIt.type(BODY, '{"model":"m","messages":[]}');
  tryIt.send();
  const sure = tryIt.view()?.confirm;
  assert.deepEqual([sure?.red, sure?.yes, tryIt.view()?.line], [false, "Yes, send it", null]);
  assert.ok(sure?.words.startsWith("This changes no settings, but it runs the model m to write a reply."), sure?.words ?? "no question");
  assert.ok(sure?.request.endsWith(`\n\n${chat}`), sure?.request ?? "no question");
  tryIt.cancel();
  assert.equal(sent.length, 0);
  // Yes sends exactly what it showed; nothing asks the changes bar.
  tryIt.send();
  tryIt.yes();
  assert.deepEqual([sent[0]?.method, sent[0]?.address, sent[0]?.body], ["POST", "/v1/chat/completions", chat]);
  await sent[0]?.answer(STAGED);
  assert.deepEqual([tryIt.view()?.answer?.status, tryIt.view()?.answer?.why, changed()], ["200 OK", null, 0]);
});
