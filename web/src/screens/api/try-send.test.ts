// Try it's one request on its way (try-send.ts; E-2.4; decisions 551, 558
// and 564; the owner's decision 537, rules 5 and 6): what Send would send,
// the line when it is not sent (a typed key, or a chat asking for a stream),
// the time limit (300 s for a chat sent whole, 30 s for the rest), and the
// answer: a change that went through asks the changes bar (not on /docs, not
// a dry run, never a POST that changes no settings); stopped, nothing comes.
// Node's own test runner.

import assert from "node:assert/strict";
import { mock, test } from "node:test";

import { CHAT_LIMIT_MS, NOT_SENT, type Outcome, type Sender, TIME_LIMIT_MS, limitOf, notSentLine, prepared, sendOne, timedOut } from "./try-send.ts";

type Row = Parameters<typeof prepared>[0];
type Raw = NonNullable<Awaited<ReturnType<Sender["send"]>>>;

const CHAT_BODY = '{\n  "model": "Qwen3-8B-Q4_K_M",\n  "messages": [],\n  "stream": false\n}';

/** `POST /v1/chat/completions`, with `extra`. */
function chatRow(extra: Partial<Row> = {}): Row {
  return {
    key: "POST /v1/chat/completions",
    method: "POST",
    path: "/v1/chat/completions",
    name: "create_chat_completion",
    group: "Serving routes for local models",
    description: "Sends a chat to a local model. More.",
    signIn: "keyless-here",
    marks: [],
    parameters: [],
    request: null,
    answers: [],
    tryIt: { offered: true, kind: "light" },
    boxes: [],
    body: { example: CHAT_BODY, writeOnly: [], whole: true },
    ...extra,
  };
}

/** `PATCH /admin/settings/{section}`, staged. */
function patchRow(): Row {
  return chatRow({
    key: "PATCH /admin/settings/{section}",
    method: "PATCH",
    path: "/admin/settings/server",
    marks: [{ words: "Waits for Apply", code: "", kind: "staged" }],
    tryIt: { offered: true, kind: "ask" },
    body: { example: "{}", writeOnly: ["api_key"], whole: false },
  });
}

/** A fake sender: what it was asked, how to answer, and how often the changes bar was asked. */
function sender() {
  const asked: { address: string; body: string | null; signal: AbortSignal; answer: (raw: Raw | undefined) => Promise<void> }[] = [];
  let changed = 0;
  const deps: Sender = {
    send(_method, address, _headers, signal, body = null) {
      return new Promise((resolve) => {
        const answer = async (raw: Raw | undefined) => {
          resolve(raw);
          await new Promise((done) => setTimeout(done, 0));
        };
        asked.push({ address, body, signal, answer });
      });
    },
    changed() {
      changed += 1;
    },
  };
  return { deps, asked, changed: () => changed };
}

const OK: Raw = { status: 200, body: '{"staged":["x"]}', contentType: "application/json", etag: null, ms: 5, bytes: 16 };

test("e2_4_try_it_chats_are_sent_whole_and_wait_longer", async () => {
  // "stream": true is not sent: its line; no stream: "stream": false added (shown, then sent so).
  const chat = chatRow();
  assert.equal(notSentLine(prepared(chat, { body: '{"model":"m","stream":true}' })), "Chats are sent whole here: set stream to false.");
  const added = prepared(chat, { body: '{"model":"m"}' });
  assert.equal(notSentLine(added), null);
  assert.equal(added.body?.text, '{\n  "model": "m",\n  "stream": false\n}');
  assert.equal(added.ready, true);
  // A typed key's line comes first.
  assert.ok(notSentLine(prepared(patchRow(), { body: '{"api_key":"sk-typed","stream":true}' }))?.startsWith("Not sent: /api_key looks like a key."));
  // A chat waits up to 300 s (S-8.5 lets a reply's first word take 1200 s); every other route 30 s.
  assert.equal(CHAT_LIMIT_MS, 300_000);
  assert.equal(TIME_LIMIT_MS, 30_000);
  assert.equal(limitOf(chat), CHAT_LIMIT_MS);
  assert.equal(limitOf(chatRow({ body: { example: "{}", writeOnly: [], whole: false } })), TIME_LIMIT_MS);
  assert.equal(limitOf(chatRow({ body: null })), TIME_LIMIT_MS);
  mock.timers.enable({ apis: ["setTimeout"] });
  try {
    const { deps, asked } = sender();
    const seen: Outcome[] = [];
    sendOne(deps, chat, added, "screen", (outcome) => void seen.push(outcome));
    assert.equal(asked[0]?.body, '{\n  "model": "m",\n  "stream": false\n}');
    mock.timers.tick(TIME_LIMIT_MS);
    assert.equal(asked[0]?.signal.aborted, false);
    mock.timers.tick(CHAT_LIMIT_MS - TIME_LIMIT_MS);
    assert.equal(asked[0]?.signal.aborted, true);
    assert.deepEqual(seen, [{ answer: null, line: "No answer within 300 s: Try it stopped waiting." }]);
    assert.equal(timedOut(CHAT_LIMIT_MS), "No answer within 300 s: Try it stopped waiting.");
    assert.equal(timedOut(), "No answer within 30 s: Try it stopped waiting.");
  } finally {
    mock.timers.reset();
  }
});

test("e2_4_try_it_a_staged_change_reaches_the_changes_bar", async () => {
  const { deps, asked, changed } = sender();
  const seen: Outcome[] = [];
  const settle = (outcome: Outcome) => void seen.push(outcome);
  const patch = patchRow();
  const values = { body: '{"log_level":"debug"}' };
  const stops = [sendOne(deps, patch, prepared(patch, values), "screen", settle)];
  await asked[0]?.answer(OK);
  assert.equal(seen[0]?.answer?.why?.words, "Staged: it waits in the orange bar at the top until you press Apply.");
  assert.equal(changed(), 1, "the changes bar is asked at once");
  // A refusal changes nothing.
  stops.push(sendOne(deps, patch, prepared(patch, values), "screen", settle));
  await asked[1]?.answer({ status: 422, body: "{}", contentType: "application/json", etag: null, ms: 1, bytes: 2 });
  assert.equal(changed(), 1);
  // On /docs there is no bar: other words, nothing asked (decision 549).
  stops.push(sendOne(deps, patch, prepared(patch, values), "docs", settle));
  await asked[2]?.answer(OK);
  assert.equal(seen[2]?.answer?.why?.words, "Staged: it waits for Apply on the Settings page.");
  assert.equal(changed(), 1);
  // A POST that changes no settings never asks it, and its answer is a plain one.
  const chat = chatRow();
  stops.push(sendOne(deps, chat, prepared(chat, { body: CHAT_BODY }), "screen", settle));
  await asked[3]?.answer(OK);
  assert.equal(changed(), 1);
  assert.equal(seen[3]?.answer?.status, "200 OK");
  assert.equal(seen[3]?.answer?.why, null);
  // Nothing sent: the plain line. Stopped: nothing comes, and the request is stopped.
  stops.push(sendOne(deps, chat, prepared(chat, { body: CHAT_BODY }), "screen", settle));
  await asked[4]?.answer(undefined);
  assert.deepEqual(seen[4], { answer: null, line: NOT_SENT });
  const stop = sendOne(deps, chat, prepared(chat, { body: CHAT_BODY }), "screen", settle);
  stop();
  assert.equal(asked[5]?.signal.aborted, true);
  await asked[5]?.answer(OK);
  assert.equal(seen.length, 5);
  for (const done of stops) {
    done();
  }
});
