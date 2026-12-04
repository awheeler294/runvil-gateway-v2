// The Stop box's controller (controller.ts, S-20.28; the owner's approved
// sketch sketches/stop-button.html): the button asks first in the page's own
// box, Cancel goes back, Stop sends the one call and on acceptance shows the
// stopped screen; a refusal is a red notice with the button still usable;
// nothing is offered in Workshop's panel. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type StopReply, type StopView, openStop } from "./controller.ts";

function setup(mode: "browser" | "panel", reply: StopReply = { kind: "accepted" }) {
  const views: StopView[] = [];
  let sent = 0;
  const stop = openStop(
    {
      mode: () => mode,
      stop: () => {
        sent += 1;
        return Promise.resolve(reply);
      },
    },
    (view) => views.push(view),
  );
  return { stop, last: () => views.at(-1), sent: () => sent };
}

test("s20_28_the_button_asks_first_and_cancel_sends_nothing", async () => {
  const run = setup("browser");
  assert.deepEqual(run.last(), { phase: "idle", error: null, shown: true });
  await run.stop.press("ask");
  assert.equal(run.last()?.phase, "asking");
  await run.stop.press("cancel");
  assert.equal(run.last()?.phase, "idle");
  assert.equal(run.sent(), 0);
});

test("s20_28_stop_sends_one_call_and_shows_the_stopped_words", async () => {
  const run = setup("browser");
  await run.stop.press("ask");
  await run.stop.press("stop");
  assert.equal(run.sent(), 1);
  assert.equal(run.last()?.phase, "stopped");
  await run.stop.press("stop");
  assert.equal(run.sent(), 1, "once stopped, nothing more is sent");
});

test("s20_28_stop_without_asking_sends_nothing", async () => {
  const run = setup("browser");
  await run.stop.press("stop");
  assert.equal(run.sent(), 0);
});

test("s20_28_a_refusal_is_a_red_notice_and_the_button_stays_usable", async () => {
  const run = setup("browser", { kind: "refused", words: "The Settings page works only on the computer the Gateway runs on." });
  await run.stop.press("ask");
  await run.stop.press("stop");
  assert.deepEqual(run.last(), { phase: "idle", error: "The Settings page works only on the computer the Gateway runs on.", shown: true });
  await run.stop.press("ask");
  assert.equal(run.last()?.error, null, "asking again clears the notice");
});

test("s20_28_in_workshops_panel_nothing_is_offered_or_sent", async () => {
  const run = setup("panel");
  assert.equal(run.last()?.shown, false);
  await run.stop.press("ask");
  await run.stop.press("stop");
  assert.equal(run.sent(), 0);
  assert.equal(run.last()?.phase, "idle");
});
