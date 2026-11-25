// The cloud model sheet's store (sheet.ts, S-20.19, S-16.30, S-16.31):
// asked again every second only while it is still downloading and a screen
// watches; "no sheet" kept with its message; Refresh one at a time, a
// failed one keeping the sheet in use. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { CLOUD_MODELS, LOADING_EVERY_MS, REFRESH, type SheetDeps, type SheetView, sheetStore } from "./sheet.ts";

type Answer = NonNullable<Awaited<ReturnType<SheetDeps["send"]>>>;

const JSON_TYPE = "application/json";

function json(status: number, body: unknown): Answer {
  return { status, body: JSON.stringify(body), contentType: JSON_TYPE };
}

const LOADING = json(503, {
  error: { message: "the cloud model sheet is still downloading", type: "server_error", code: "cloud_models_loading" },
});
const FAILED = json(502, {
  error: { message: "cloud model sheet download from x failed: refused", type: "server_error", code: "cloud_models_unavailable" },
});

function sheet(name: string): unknown {
  return { schema_version: 1, generated_at: "2026-11-24T06:00:00Z", providers: { [name]: { display_name: name, models: [] } } };
}

/** A store on fake timers and a fake Gateway. */
function fake() {
  const timers = new Map<number, () => Promise<void>>();
  let next = 0;
  const answers: (Answer | undefined)[] = [];
  const sent: string[] = [];
  const reported: (Answer | undefined)[] = [];
  const notices: string[] = [];
  const held: ((answer: Answer | undefined) => void)[] = [];
  let hold = false;
  const deps: SheetDeps = {
    send(method, path, body) {
      sent.push(`${method} ${path}${body === null ? "" : ` ${body}`}`);
      if (hold) {
        return new Promise((done) => held.push(done));
      }
      return Promise.resolve(answers.shift());
    },
    report(answer) {
      reported.push(answer);
      return undefined;
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, LOADING_EVERY_MS);
      next += 1;
      const id = next;
      timers.set(id, task);
      void task();
      return () => timers.delete(id);
    },
    notify(kind, text) {
      notices.push(`${kind}: ${text}`);
    },
  };
  return {
    store: sheetStore(deps),
    answers,
    sent,
    reported,
    notices,
    held,
    hold(on: boolean) {
      hold = on;
    },
    timers: () => timers.size,
    async tick() {
      for (const task of timers.values()) {
        await task();
      }
    },
  };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve();
  }
}

test("s20_19_s16_30_the_sheet_is_asked_every_second_only_while_it_downloads_and_a_screen_watches", async () => {
  const f = fake();
  assert.equal(f.timers(), 0, "nothing is asked before a screen watches");
  const heard: SheetView[] = [];
  f.answers.push(LOADING);
  const stop = f.store.watch((now) => heard.push(now));
  await settle();
  assert.equal(f.store.now().phase, "loading");
  f.answers.push(LOADING);
  await f.tick();
  f.answers.push(json(200, sheet("groq")));
  await f.tick();
  assert.equal(f.store.now().phase, "ready");
  assert.equal(f.store.now().sheet?.providers[0]?.name, "groq");
  await f.tick();
  await f.tick();
  assert.deepEqual(f.sent, [`GET ${CLOUD_MODELS}`, `GET ${CLOUD_MODELS}`, `GET ${CLOUD_MODELS}`], "not asked again once read");
  assert.deepEqual(f.notices, [], "a sheet still downloading is no error");
  assert.deepEqual(
    heard.map((view) => view.phase),
    ["unknown", "loading", "ready"],
  );
  stop();
  assert.equal(f.timers(), 0, "no timer remains after the last watcher goes");
  f.answers.push(json(200, sheet("mistral")));
  const again = f.store.watch(() => undefined);
  await settle();
  assert.equal(f.sent.length, 4, "a screen opened again asks afresh");
  assert.equal(f.store.now().sheet?.providers[0]?.name, "mistral");
  again();
});

test("s20_19_s16_30_no_sheet_is_kept_with_its_message_and_not_asked_again", async () => {
  const f = fake();
  f.answers.push(FAILED);
  const stop = f.store.watch(() => undefined);
  await settle();
  await f.tick();
  assert.deepEqual(f.store.now(), {
    phase: "missing",
    sheet: null,
    message: "cloud model sheet download from x failed: refused",
    refreshing: false,
  });
  assert.equal(f.sent.length, 1);
  assert.deepEqual(f.notices, [], "the message is shown in place, with Refresh, not as a notice");
  stop();
});

test("s20_19_s20_6_an_answer_that_is_not_a_sheet_and_no_answer_are_shown_as_s20_6_says", async () => {
  const f = fake();
  f.answers.push(json(200, { providers: [] }));
  const stop = f.store.watch(() => undefined);
  await settle();
  assert.deepEqual(f.notices, ["error: The Gateway sent an answer this page can't read (200)."]);
  assert.equal(f.store.now().phase, "unknown");
  f.answers.push({ status: 0, body: "", contentType: null });
  await f.tick();
  assert.equal(f.reported.length, 1, "no answer goes to the page's own reading (the banner)");
  assert.equal(f.store.now().phase, "unknown", "and is asked again");
  stop();
});

test("s20_19_s16_31_refresh_runs_one_at_a_time_and_a_failed_one_keeps_the_sheet", async () => {
  const f = fake();
  f.answers.push(json(200, sheet("groq")));
  const stop = f.store.watch(() => undefined);
  await settle();
  f.hold(true);
  const first = f.store.refresh();
  const second = f.store.refresh();
  assert.equal(f.store.now().refreshing, true);
  assert.deepEqual(f.sent.slice(1), [`POST ${REFRESH}`], "a second Refresh waits for the first");
  f.held[0]?.(FAILED);
  await Promise.all([first, second]);
  assert.deepEqual(f.notices, ["error: cloud model sheet download from x failed: refused"]);
  assert.equal(f.store.now().phase, "ready");
  assert.equal(f.store.now().sheet?.providers[0]?.name, "groq", "the sheet in use stays");
  assert.equal(f.store.now().refreshing, false);
  f.hold(false);
  f.answers.push(json(200, sheet("mistral")));
  await f.store.refresh();
  assert.equal(f.store.now().sheet?.providers[0]?.name, "mistral", "redrawn with the new sheet");
  f.answers.push({ status: 0, body: "", contentType: null });
  await f.store.refresh();
  assert.equal(f.reported.length, 1);
  assert.equal(f.store.now().sheet?.providers[0]?.name, "mistral");
  stop();
});

test("s20_19_s16_31_a_refresh_with_no_sheet_yet_gives_the_sheet", async () => {
  const f = fake();
  f.answers.push(FAILED);
  const stop = f.store.watch(() => undefined);
  await settle();
  f.answers.push(json(200, sheet("groq")));
  await f.store.refresh();
  assert.equal(f.store.now().phase, "ready");
  assert.equal(f.store.now().message, null);
  stop();
});

test("s20_19_s16_30_only_502_cloud_models_unavailable_means_no_sheet", async () => {
  const f = fake();
  f.answers.push(json(500, { error: { message: "something broke", type: "server_error", code: "internal_error" } }));
  const stop = f.store.watch(() => undefined);
  await settle();
  assert.equal(f.store.now().phase, "unknown", "another error is not \"no sheet\"");
  assert.equal(f.reported.length, 1, "it is shown as S-20.6 says");
  f.answers.push(json(200, sheet("groq")));
  await f.tick();
  assert.equal(f.store.now().phase, "ready", "and the sheet is asked again");
  stop();
});
