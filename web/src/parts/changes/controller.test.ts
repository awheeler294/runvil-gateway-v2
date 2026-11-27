// The changes bar's controller (controller.ts, S-20.21, S-20.6, E-1.2,
// E-1.3, the owner's approved sketch sketches/changes-not-applied-bar.html)
// on a fake changes store: the bar only while something is staged, with its
// count; Review and its rows, keys only in words, the restart line; Apply
// with "Applying…"; every refusal shown in the review; a 412 on Apply
// showing the new review; Revert asking first in the page's own panel; the
// restart notice. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import {
  APPLYING,
  type ApplyOutcome,
  BAR_TITLE,
  type BarView,
  type Changes,
  HAND_EDIT,
  HIDE_REVIEW,
  REVIEW,
  RESTART_LINE,
  RESTART_NOTICE,
  type Review,
  type RevertOutcome,
  STALE_REVERT,
  countText,
  openBar,
  revertQuestion,
} from "./controller.ts";

function review(rows: number, more: Partial<Review> = {}): Review {
  return {
    pending: true,
    revision: "r1",
    restartRequired: false,
    fileChanged: false,
    config: {},
    rows: Array.from({ length: rows }, (_, at) => ({
      path: `local.setting_${at}`,
      now: "1",
      after: "2",
      when: "next load",
      secret: false,
      restart: false,
    })),
    ...more,
  };
}

/** A fake store whose Apply and Revert answer what the test planned. */
function setup(first: Partial<Changes> = {}) {
  let value: Changes = { known: true, dirty: true, busy: null, restart: false, review: review(3), ...first };
  const watchers = new Set<(now: Changes) => void>();
  const applies: ApplyOutcome[] = [];
  const reverts: RevertOutcome[] = [];
  const asked: string[] = [];
  const restarts: string[] = [];
  let cleared = 0;
  const views: BarView[] = [];
  const set = (next: Partial<Changes>): void => {
    value = { ...value, ...next };
    for (const watcher of [...watchers]) {
      watcher(value);
    }
  };
  const bar = openBar(
    {
      store: {
        now: () => value,
        watch(watcher) {
          watchers.add(watcher);
          watcher(value);
          return () => watchers.delete(watcher);
        },
        review() {
          asked.push("review");
          set({ review: review(2) });
          return Promise.resolve(value.review ?? undefined);
        },
        async apply() {
          asked.push("apply");
          set({ busy: "apply" });
          await Promise.resolve();
          set({ busy: null });
          return applies.shift() ?? { kind: "failed" };
        },
        async revert() {
          asked.push("revert");
          set({ busy: "revert" });
          await Promise.resolve();
          set({ busy: null });
          return reverts.shift() ?? { kind: "failed" };
        },
      },
      restart: (text) => restarts.push(text),
      clearNotices: () => {
        cleared += 1;
      },
    },
    (view) => views.push(view),
  );
  return { bar, set, applies, reverts, asked, restarts, views, view: () => views.at(-1), watchers: () => watchers.size, cleared: () => cleared };
}

test("s20_21_the_bar_shows_only_while_something_is_staged_with_its_count", () => {
  const f = setup({ dirty: false, review: null });
  assert.equal(f.view()?.shown, false);
  f.set({ dirty: true });
  assert.equal(f.view()?.shown, true);
  assert.equal(f.view()?.count, null, "no count before the review is read");
  f.set({ review: review(1) });
  assert.equal(f.view()?.count, "· 1 change");
  f.set({ review: review(7) });
  assert.equal(f.view()?.count, "· 7 changes");
  assert.equal(BAR_TITLE, "Changes not applied yet");
  assert.equal(countText(2), "· 2 changes");
  assert.equal(f.view()?.reviewButton, REVIEW);
  assert.equal(f.view()?.review, null, "Review is closed at first");
  f.bar.stop();
  assert.equal(f.watchers(), 0, "closed: it watches nothing");
});

test("s20_21_s2_8_review_shows_the_rows_and_the_restart_line", async () => {
  const f = setup({ review: null });
  await f.bar.press({ does: "review" });
  assert.deepEqual(f.asked, ["review"], "read when there is none yet");
  assert.equal(f.view()?.reviewButton, HIDE_REVIEW);
  assert.equal(f.view()?.review?.rows.length, 2);
  assert.equal(f.view()?.review?.restartLine, null);
  assert.equal(f.view()?.review?.problem, null);
  f.set({ review: review(1, { restartRequired: true }) });
  assert.equal(f.view()?.review?.restartLine, RESTART_LINE);
  assert.equal(RESTART_LINE, "Some of these take effect when the Gateway restarts.");
  f.set({ review: review(1, { fileChanged: true }) });
  assert.equal(f.view()?.review?.problem, HAND_EDIT, "a hand edit is said before Apply");
  assert.equal(HAND_EDIT, "gateway.toml was changed by hand after these changes were staged: stage them again or revert them.");
  await f.bar.press({ does: "review" });
  assert.equal(f.view()?.review, null);
  assert.equal(f.view()?.reviewButton, REVIEW);
  assert.deepEqual(f.asked, ["review"], "kept by the store: not read again");
});

test("s20_21_s20_6_apply_shows_applying_then_closes_and_the_restart_notice_stays", async () => {
  const f = setup();
  f.applies.push({ kind: "applied", restartRequired: true });
  await f.bar.press({ does: "review" });
  const applying = f.bar.press({ does: "apply" });
  assert.equal(f.view()?.applying, true);
  assert.equal(f.view()?.busy, true, "the buttons wait");
  assert.equal(APPLYING, "Applying…");
  await applying;
  assert.equal(f.view()?.applying, false);
  assert.equal(f.view()?.review, null, "the review closes");
  f.set({ restart: true, dirty: false, review: null });
  assert.deepEqual(f.restarts, [RESTART_NOTICE]);
  assert.equal(RESTART_NOTICE, "Restart the Gateway for these changes: Quit it from the tray and start it again.");
  assert.equal(f.view()?.shown, false);
});

test("s20_21_e1_3_s2_9_s20_36_every_refusal_is_shown_in_the_review_and_only_a_failed_apply_links_to_the_log", async () => {
  for (const [status, code, message] of [
    [409, "config_file_changed", "gateway.toml was changed by hand after these changes were staged: stage them again or revert them."],
    [422, "config_write_rejected", "in config: 2 problem(s): timeouts.load_stall_seconds must be at least 1; model name \"a\" is used more than once"],
    [500, "apply_reload_failed", "the home-network address could not be opened"],
    [500, "config_write_error", "gateway.toml could not be written"],
    [503, "apply_cancelled", "the apply was cancelled"],
  ] as const) {
    const f = setup();
    f.applies.push({ kind: "refused", refusal: { status, code, message, problems: [] } });
    await f.bar.press({ does: "apply" });
    assert.equal(f.view()?.shown, true, code);
    assert.equal(f.view()?.review?.problem, message, `${code}: the review opens with the message`);
    assert.equal(f.view()?.review?.problemLog, status === 500, `${code}: the Gateway's log is linked only when the apply failed (decision 538)`);
    f.applies.push({ kind: "applied", restartRequired: false });
    const again = f.bar.press({ does: "apply" });
    assert.equal(f.view()?.review?.problem, null, `${code}: gone when Apply is pressed again`);
    await again;
  }
});

test("s20_21_a_refusal_goes_when_the_review_is_read_again_for_a_new_staging", async () => {
  const f = setup();
  f.applies.push({ kind: "refused", refusal: { status: 422, code: "config_write_rejected", message: "2 problems", problems: [] } });
  await f.bar.press({ does: "apply" });
  assert.equal(f.view()?.review?.problem, "2 problems");
  f.set({ dirty: true });
  assert.equal(f.view()?.review?.problem, "2 problems", "the same review: kept");
  f.set({ review: review(2, { revision: "r2" }) });
  assert.equal(f.view()?.review?.problem, null, "staged again by a program: the old refusal goes");
  assert.equal(f.view()?.review?.rows.length, 2);
});

test("s20_6_old_notices_are_cleared_when_apply_starts_as_the_sketch_does", async () => {
  const f = setup();
  f.applies.push({ kind: "applied", restartRequired: false });
  await f.bar.press({ does: "revert" });
  await f.bar.press({ does: "no" });
  assert.equal(f.cleared(), 0, "only Apply clears them");
  await f.bar.press({ does: "apply" });
  assert.equal(f.cleared(), 1);
});

test("s20_21_e1_2_a_412_on_apply_shows_the_new_review", async () => {
  const f = setup();
  f.applies.push({ kind: "stale", review: review(4) });
  f.set({ review: review(4) });
  await f.bar.press({ does: "apply" });
  assert.equal(f.view()?.review?.rows.length, 4, "the new review, open");
  assert.equal(f.view()?.review?.problem, null, "no message: the review is shown instead");
  assert.equal(f.view()?.count, "· 4 changes");
});

test("s20_21_s20_6_revert_asks_first_in_the_pages_own_panel", async () => {
  const f = setup();
  await f.bar.press({ does: "revert" });
  assert.equal(f.view()?.question, "Revert all 3 changes? They are thrown away, and the settings in use stay as they are.");
  await f.bar.press({ does: "no" });
  assert.equal(f.view()?.question, null);
  assert.deepEqual(f.asked, [], "Cancel sends nothing");
  assert.equal(revertQuestion(1), "Revert this change? It is thrown away, and the settings in use stay as they are.");
  assert.equal(revertQuestion(null), "Revert the changes? They are thrown away, and the settings in use stay as they are.");

  f.reverts.push({ kind: "refused", refusal: { status: 500, code: "config_write_error", message: "gateway.toml.next could not be deleted", problems: [] } });
  await f.bar.press({ does: "revert" });
  await f.bar.press({ does: "yes" });
  assert.equal(f.view()?.question, null);
  assert.equal(f.view()?.review?.problem, "gateway.toml.next could not be deleted");
  assert.equal(f.view()?.review?.problemLog, false, "a failed Revert links to no log");

  f.reverts.push({ kind: "stale", review: review(2) });
  await f.bar.press({ does: "revert" });
  await f.bar.press({ does: "yes" });
  assert.equal(f.view()?.review?.problem, STALE_REVERT, "a 412 on Revert says the settings changed");
  assert.equal(STALE_REVERT, "The settings changed since you opened this. Look over the changes and choose Revert again.");

  f.reverts.push({ kind: "reverted" });
  await f.bar.press({ does: "revert" });
  await f.bar.press({ does: "yes" });
  assert.equal(f.view()?.review, null);
  assert.deepEqual(f.asked, ["revert", "revert", "revert"]);
});

test("s20_21_a_bar_that_goes_forgets_its_review_question_and_problem", async () => {
  const f = setup();
  f.applies.push({ kind: "refused", refusal: { status: 503, code: "apply_cancelled", message: "cancelled", problems: [] } });
  await f.bar.press({ does: "apply" });
  await f.bar.press({ does: "revert" });
  f.set({ dirty: false, review: null });
  f.set({ dirty: true, review: review(1) });
  assert.equal(f.view()?.review, null);
  assert.equal(f.view()?.question, null);
});

test("s20_21_nothing_is_pressed_while_an_apply_or_revert_waits", async () => {
  const f = setup({ busy: "revert" });
  await f.bar.press({ does: "apply" });
  await f.bar.press({ does: "revert" });
  assert.deepEqual(f.asked, []);
  assert.equal(f.view()?.question, null);
  assert.equal(f.view()?.applying, false, "Applying… only for Apply");
});
