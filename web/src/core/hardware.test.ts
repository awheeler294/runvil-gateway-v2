// The one `GET /admin/system` source (hardware.ts) the hardware pills and
// the fit badge's memory share: one timer and one call every 15 s however
// many watch it, an answer that never came is not passed on, and no timer
// remains once nobody watches (S-20.8, S-20.10). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { HARDWARE_EVERY_MS, systemSource } from "./hardware.ts";

test("s20_8_s20_10_the_pills_and_the_badge_share_one_system_call_and_timer", async () => {
  let timers = 0;
  let asked = 0;
  const tasks: (() => Promise<void>)[] = [];
  const answers: unknown[] = [{ ram: { free_bytes: 1 } }, undefined, { ram: { free_bytes: 2 } }];
  const source = systemSource({
    ask() {
      asked += 1;
      return Promise.resolve(answers.shift());
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, HARDWARE_EVERY_MS);
      timers += 1;
      tasks.push(task);
      return () => {
        timers -= 1;
      };
    },
  });
  const heard: unknown[][] = [[], [], [], [], []];
  const stops = heard.map((list) => source.watch((now) => list.push(now)));
  assert.equal(timers, 1, "five watchers (four pills and the badge), one timer");
  for (const task of tasks) {
    await task();
    await task();
    await task();
  }
  assert.equal(asked, 3, "one call each time, for all of them");
  for (const list of heard) {
    assert.deepEqual(list, [undefined, { ram: { free_bytes: 1 } }, { ram: { free_bytes: 2 } }], "no answer is not passed on");
  }
  for (const stop of stops) {
    stop();
  }
  assert.equal(timers, 0, "no timer remains once nobody watches");
});
