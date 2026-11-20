// The page's timer (poll.ts) on a fake clock and a fake "showing" switch:
// it asks while showing, waits while hidden, never waits for a lost reply,
// asks every 5 s while the Gateway cannot be reached, can be asked again at
// once, and its stop leaves no timer and no listener behind
// (OVERNIGHT-DECISIONS.md, entry 3). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type PollEnv, UNREACHABLE_MS, askAgain, asking, every, repeat, routes } from "./poll.ts";

/** The routes with timers when this file starts. */
const routesBefore = routes();

/** A fake clock, page and Gateway for `repeat`. */
interface Fake extends PollEnv {
  /** Moves the clock on by `ms`, running the timers due. */
  run(ms: number): Promise<void>;
  /** Timers set and not yet run or cleared. */
  timers(): number;
  /** Listeners waiting for the page to show. */
  listeners(): number;
  /** Shows or hides the page. */
  show(showing: boolean): void;
  calling: boolean;
  lost: boolean;
}

function fake(): Fake {
  let clock = 0;
  let id = 0;
  const timers = new Map<number, { at: number; run: () => void }>();
  const listeners = new Set<() => void>();
  let showing = true;
  const env: Fake = {
    calling: true,
    lost: false,
    live: () => env.calling,
    unreachable: () => env.lost,
    showing: () => showing,
    whenShown(run) {
      listeners.add(run);
      return () => listeners.delete(run);
    },
    setTimeout(run, ms) {
      id += 1;
      timers.set(id, { at: clock + ms, run });
      return id;
    },
    clearTimeout(handle) {
      timers.delete(handle as number);
    },
    async run(ms) {
      const end = clock + ms;
      for (;;) {
        await settle();
        const due = [...timers.entries()].filter(([, timer]) => timer.at <= end).sort((a, b) => a[1].at - b[1].at)[0];
        if (due === undefined) {
          break;
        }
        timers.delete(due[0]);
        clock = due[1].at;
        due[1].run();
      }
      clock = end;
      await settle();
    },
    timers: () => timers.size,
    listeners: () => listeners.size,
    show(now) {
      showing = now;
      if (now) {
        for (const run of [...listeners]) {
          listeners.delete(run);
          run();
        }
      }
    },
  };
  return env;
}

/** Lets promises that are already settled run their callbacks. */
async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

test("s20_5_a_timer_asks_now_and_again_and_its_stop_leaves_no_timer", async () => {
  const env = fake();
  let asked = 0;
  const repeater = repeat(5_000, async () => {
    asked += 1;
  }, env);
  await env.run(0);
  assert.equal(asked, 1, "asked at once");
  await env.run(5_000);
  assert.equal(asked, 2);
  assert.equal(env.timers(), 1, "one timer waits for the next ask");
  repeater.stop();
  repeater.stop();
  assert.equal(env.timers(), 0, "no timer remains after the stop");
  await env.run(60_000);
  assert.equal(asked, 2, "nothing is asked after the stop");
});

test("s20_5_a_timer_waits_while_hidden_and_its_stop_removes_the_listener", async () => {
  const env = fake();
  env.show(false);
  let asked = 0;
  const repeater = repeat(1_000, async () => {
    asked += 1;
  }, env);
  await env.run(10_000);
  assert.equal(asked, 0, "nothing is asked while hidden");
  assert.equal(env.timers(), 0);
  assert.equal(env.listeners(), 1);
  env.show(true);
  await env.run(0);
  assert.equal(asked, 1, "asked once showing");
  env.show(false);
  await env.run(1_000);
  assert.equal(env.listeners(), 1);
  repeater.stop();
  assert.equal(env.listeners(), 0, "no listener remains after the stop");
  assert.equal(env.timers(), 0);
  env.show(true);
  await env.run(5_000);
  assert.equal(asked, 1);
});

test("s20_6_a_lost_reply_does_not_stop_the_next_ask_and_no_gateway_means_every_5_seconds", async () => {
  const env = fake();
  const answers: (() => void)[] = [];
  const repeater = repeat(15_000, () => new Promise<void>((done) => answers.push(done)), env);
  await env.run(0);
  assert.equal(answers.length, 1);
  await env.run(15_000);
  assert.equal(answers.length, 2, "asked again although the first reply never came");
  env.lost = true;
  answers[1]?.();
  await env.run(0);
  await env.run(UNREACHABLE_MS);
  assert.equal(answers.length, 3, "every 5 seconds while the Gateway cannot be reached");
  answers[0]?.();
  await env.run(0);
  assert.equal(env.timers(), 1, "a late reply to an old ask starts no second timer");
  repeater.stop();
  assert.equal(env.timers(), 0);
});

test("s20_3_a_timer_asks_nothing_once_the_page_may_not_call", async () => {
  const env = fake();
  env.calling = false;
  let asked = 0;
  repeat(1_000, async () => {
    asked += 1;
  }, env);
  await env.run(10_000);
  assert.equal(asked, 0);
  assert.equal(env.timers() + env.listeners(), 0);
});

test("s20_8_s20_11_asking_again_runs_the_timers_of_that_route_at_once_and_keeps_one_timer_each", async () => {
  const env = fake();
  let system = 0;
  let other = 0;
  const stopSystem = every(15_000, async () => {
    system += 1;
  }, "/admin/system", env);
  const stopOther = every(15_000, async () => {
    other += 1;
  }, "/admin/library", env);
  await env.run(0);
  assert.deepEqual([system, other], [1, 1]);
  await env.run(1_000);
  askAgain("/admin/system");
  await env.run(0);
  assert.deepEqual([system, other], [2, 1], "only that route's timers ask again");
  assert.equal(env.timers(), 2, "still one timer each");
  await env.run(15_000);
  assert.deepEqual([system, other], [3, 2], "the next ask counts from the one asked again");
  stopSystem();
  askAgain("/admin/system");
  await env.run(0);
  assert.equal(system, 3, "a stopped timer is not asked again");
  stopOther();
  assert.equal(env.timers(), 0);
});

test("s20_5_a_route_whose_last_timer_stopped_is_forgotten", async () => {
  const env = fake();
  const first = every(1_000, async () => {}, "/admin/forgotten", env);
  const second = every(1_000, async () => {}, "/admin/forgotten", env);
  assert.equal(asking("/admin/forgotten"), 2);
  first();
  assert.equal(asking("/admin/forgotten"), 1);
  second();
  second();
  assert.equal(asking("/admin/forgotten"), 0);
  assert.equal(routes(), routesBefore, "no empty set is kept for the route");
});
