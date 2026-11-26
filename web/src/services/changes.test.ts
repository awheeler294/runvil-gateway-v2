// The changes waiting to be applied (changes.ts, S-20.21, S-20.4, S-2.8 to
// S-2.10, E-1.2, E-1.3): `GET /admin/config-dirty` every 5 seconds only
// while watched and afresh after each staging; the review; Apply and
// Revert with the revision of the latest review (decision 453), every
// refusal kept for the review, and `apply` and `revert` told to Workshop's
// panel. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { APPLIED, DIRTY_EVERY_MS, REVERTED, type Changes, type ChangesDeps, changesStore, readDirty, stagedOf } from "./changes.ts";

type Answer = NonNullable<Awaited<ReturnType<ChangesDeps["send"]>>>;

const JSON_TYPE = "application/json";

function json(status: number, body: unknown): Answer {
  return { status, body: JSON.stringify(body), contentType: JSON_TYPE };
}

function pending(revision: string): unknown {
  return {
    pending: true,
    config: {},
    changes: [{ path: "local.max_loaded_models", running: 1, pending: 2, applies: "next_load" }],
    restart_required: false,
    file_changed_since_staged: false,
    revision,
  };
}

function refusal(status: number, code: string, message: string): Answer {
  return json(status, { error: { message, type: "invalid_request_error", code } });
}

/** A store on fake timers and a fake Gateway. */
function fake() {
  const timers = new Map<number, () => Promise<void>>();
  let next = 0;
  const dirty: unknown[] = [];
  const asked: boolean[] = [];
  const answers: (Answer | undefined)[] = [];
  const sent: string[] = [];
  const told: string[] = [];
  const deps: ChangesDeps = {
    ask(fresh) {
      asked.push(fresh);
      return Promise.resolve(dirty.shift());
    },
    send(method, path, body) {
      sent.push(`${method} ${path}${body === null ? "" : ` ${body}`}`);
      return Promise.resolve(answers.shift());
    },
    report(answer) {
      told.push(`report ${answer?.status ?? "none"}`);
      return answer !== undefined && answer.status === 200 ? JSON.parse(answer.body) : undefined;
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, DIRTY_EVERY_MS);
      next += 1;
      const id = next;
      timers.set(id, task);
      void task();
      return () => timers.delete(id);
    },
    notify: (kind, text) => told.push(`${kind}: ${text}`),
    announce: (action) => told.push(`announce ${action}`),
    settled: () => told.push("settled"),
    unreadable: () => told.push("unreadable"),
  };
  return {
    store: changesStore(deps),
    dirty,
    asked,
    answers,
    sent,
    told,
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

test("s20_21_s2_8_the_dirty_check_is_read_field_by_field", () => {
  assert.deepEqual(readDirty({ dirty: true, files: [], sections: ["local"], revision: "r1" }), { dirty: true, revision: "r1" });
  assert.deepEqual(readDirty({ dirty: "yes", revision: 3 }), { dirty: false, revision: null });
  for (const bad of [undefined, null, 3, [], {}]) {
    assert.equal(readDirty(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_21_s20_5_the_dirty_check_is_asked_every_5_seconds_while_watched_and_afresh_after_staging", async () => {
  const f = fake();
  assert.equal(f.timers(), 0);
  f.dirty.push({ dirty: true, revision: "r1" });
  f.answers.push(json(200, pending("r1")));
  const stop = f.store.watch(() => undefined);
  await settle();
  assert.equal(f.store.now().dirty, true);
  f.dirty.push({ odd: 1 });
  await f.tick();
  assert.deepEqual(f.told, ["report 200", "unreadable"]);
  assert.equal(f.store.now().dirty, true, "an unreadable answer changes nothing");
  f.dirty.push({ dirty: false, revision: "r2" });
  await f.store.refresh();
  assert.equal(f.store.now().dirty, false);
  assert.deepEqual(f.asked, [false, false, true]);
  stop();
  assert.equal(f.timers(), 0);
});

test("s20_21_s20_4_apply_carries_the_reviews_revision_and_is_told_to_workshop", async () => {
  const f = fake();
  f.answers.push(json(200, pending("3f2a")), json(200, { applied: true, reloaded: true, restart_required: true, revision: "r9" }));
  f.dirty.push({ dirty: false, revision: "r9" });
  const applying = f.store.apply();
  assert.equal(f.store.now().busy, "apply", "Applying… until the answer");
  assert.deepEqual(await applying, { kind: "applied", restartRequired: true });
  assert.deepEqual(f.sent, ["GET /admin/config-pending", "POST /admin/config-apply?revision=3f2a"], "the review is read first");
  assert.deepEqual(f.told, ["report 200", "announce apply", `success: ${APPLIED}`, "settled"]);
  assert.equal(APPLIED, "Settings applied");
  assert.equal(f.store.now().busy, null);
  assert.equal(f.store.now().restart, true, "the restart notice stays until the page is reopened");
  assert.deepEqual(f.asked, [true]);
  f.answers.push(json(200, { applied: true, reloaded: false, restart_required: false, revision: "r10" }));
  f.dirty.push({ dirty: false, revision: "r10" });
  await f.store.apply();
  assert.equal(f.store.now().restart, true, "a later apply needing none does not take it away");
  assert.equal(f.sent.at(-1), "POST /admin/config-apply?revision=r9", "the revision the last answer gave");
});

test("s20_21_s2_9_an_apply_with_nothing_staged_is_not_told", async () => {
  const f = fake();
  f.answers.push(json(200, pending("r1")));
  await f.store.review();
  f.answers.push(json(200, { applied: false, reloaded: false, restart_required: false, revision: "r1" }));
  f.dirty.push({ dirty: false, revision: "r1" });
  assert.deepEqual(await f.store.apply(), { kind: "nothing" });
  assert.equal(f.told.includes("announce apply"), false);
  assert.equal(f.store.now().restart, false);
});

test("s20_21_e1_2_a_stale_apply_shows_the_new_review_instead", async () => {
  const f = fake();
  f.answers.push(json(200, pending("r1")));
  await f.store.review();
  f.answers.push(refusal(412, "config_revision_stale", "The settings changed since you read them"), json(200, pending("r2")));
  const outcome = await f.store.apply();
  assert.equal(outcome.kind, "stale");
  assert.equal(outcome.kind === "stale" ? outcome.review?.revision : null, "r2");
  assert.equal(f.store.now().review?.revision, "r2");
  assert.equal(f.told.includes("announce apply"), false);
  assert.deepEqual(f.sent.slice(1), ["POST /admin/config-apply?revision=r1", "GET /admin/config-pending"]);
});

test("s20_21_e1_3_s2_9_every_refusal_of_apply_is_kept_for_the_review_and_the_edit_stays_staged", async () => {
  const cases: [number, string, string][] = [
    [409, "config_file_changed", "gateway.toml was changed by hand after these changes were staged: stage them again or revert them."],
    [422, "config_write_rejected", "the configuration has 2 problems"],
    [500, "apply_reload_failed", "the home-network address could not be opened"],
    [500, "config_write_error", "gateway.toml could not be written"],
    [503, "apply_cancelled", "the apply was cancelled"],
    [428, "config_revision_required", "Send the revision you read"],
  ];
  for (const [status, code, message] of cases) {
    const f = fake();
    f.answers.push(json(200, pending("r1")), refusal(status, code, message));
    f.dirty.push({ dirty: true, revision: "r1" });
    assert.deepEqual(await f.store.apply(), { kind: "refused", refusal: { status, code, message, problems: [] } }, code);
    assert.deepEqual(f.told, ["report 200"], `${code}: shown in the review, not as a notice, and not told`);
    assert.equal(f.store.now().busy, null);
  }
});

test("s20_21_s20_6_an_apply_with_no_answer_is_shown_as_s20_6_says", async () => {
  const f = fake();
  f.answers.push(json(200, pending("r1")), { status: 0, body: "", contentType: null });
  assert.deepEqual(await f.store.apply(), { kind: "failed" });
  assert.deepEqual(f.told, ["report 200", "report 0"]);
  const unread = fake();
  unread.answers.push(json(200, { nothing: true }));
  assert.deepEqual(await unread.store.apply(), { kind: "failed" }, "no review, so no revision: nothing is sent");
  assert.deepEqual(unread.sent, ["GET /admin/config-pending"]);
  assert.deepEqual(unread.told, ["report 200", "unreadable"]);
});

test("s20_21_s20_4_s2_10_revert_carries_the_revision_and_is_told_to_workshop", async () => {
  const f = fake();
  f.answers.push(json(200, pending("r1")), json(200, { reverted: ["gateway.toml.next"], revision: "r2" }));
  f.dirty.push({ dirty: false, revision: "r2" });
  assert.deepEqual(await f.store.revert(), { kind: "reverted" });
  assert.deepEqual(f.sent, ["GET /admin/config-pending", "POST /admin/config-revert?revision=r1"]);
  assert.deepEqual(f.told, ["report 200", "announce revert", `success: ${REVERTED}`, "settled"]);
  assert.equal(REVERTED, "Changes reverted.");
  f.answers.push(refusal(412, "config_revision_stale", "changed"), json(200, pending("r3")));
  const stale = await f.store.revert();
  assert.equal(stale.kind, "stale");
  f.answers.push(refusal(500, "config_write_error", "gateway.toml.next could not be deleted"));
  assert.deepEqual(await f.store.revert(), {
    kind: "refused",
    refusal: { status: 500, code: "config_write_error", message: "gateway.toml.next could not be deleted", problems: [] },
  });
});

test("s20_21_one_apply_or_revert_at_a_time", async () => {
  const f = fake();
  f.answers.push(json(200, pending("r1")), json(200, { applied: true, reloaded: true, restart_required: false, revision: "r2" }));
  f.dirty.push({ dirty: false, revision: "r2" });
  const first = f.store.apply();
  assert.deepEqual(await f.store.revert(), { kind: "busy" });
  assert.deepEqual(await f.store.apply(), { kind: "busy" });
  await first;
  assert.equal(f.sent.length, 2);
});

test("s20_21_e1_2_a_staging_after_the_review_was_read_reads_it_again_so_revert_carries_the_current_revision", async () => {
  const f = fake();
  f.answers.push(json(200, pending("rA")));
  await f.store.review();
  f.dirty.push({ dirty: true, revision: "rB" });
  f.answers.push(json(200, pending("rB")));
  await f.store.refresh();
  assert.equal(f.store.now().review?.revision, "rB", "the review shown is the current one");
  f.answers.push(json(200, { reverted: [], revision: "rC" }));
  f.dirty.push({ dirty: false, revision: "rC" });
  assert.deepEqual(await f.store.revert(), { kind: "reverted" });
  assert.equal(f.sent.at(-1), "POST /admin/config-revert?revision=rB");
  f.dirty.push({ dirty: false, revision: "rC" });
  await f.store.refresh();
  assert.equal(f.sent.length, 3, "no review open: nothing more is read");
});

test("s20_21_s20_6_an_apply_answer_that_is_not_the_one_expected_is_shown_as_s20_6_says", async () => {
  for (const body of ["not json", JSON.stringify({ reloaded: true })]) {
    const f = fake();
    f.answers.push(json(200, pending("r1")), { status: 200, body, contentType: JSON_TYPE });
    assert.deepEqual(await f.store.apply(), { kind: "failed" }, body);
    assert.deepEqual(f.told, ["report 200", "unreadable"], body);
  }
});

test("s20_21_a_done_apply_or_revert_leaves_no_old_review", async () => {
  const f = fake();
  f.answers.push(json(200, pending("r1")), json(200, { applied: true, reloaded: true, restart_required: false, revision: "r2" }));
  f.dirty.push({ dirty: false, revision: "r2" });
  await f.store.apply();
  assert.equal(f.store.now().review, null);
  f.answers.push(json(200, pending("r3")), json(200, { reverted: [], revision: "r4" }));
  await f.store.review();
  f.dirty.push({ dirty: false, revision: "r4" });
  await f.store.revert();
  assert.equal(f.store.now().review, null);
});

test("s20_21_s2_8_while_something_is_staged_the_review_is_kept_so_the_bar_can_count", async () => {
  const f = fake();
  f.dirty.push({ dirty: true, revision: "r1" });
  f.answers.push(json(200, pending("r1")));
  const stop = f.store.watch(() => undefined);
  await settle();
  assert.equal(f.store.now().review?.rows.length, 1, "read once something is staged");
  f.dirty.push({ dirty: true, revision: "r1" });
  await f.tick();
  assert.deepEqual(f.sent, ["GET /admin/config-pending"], "the same revision: not read again");
  f.dirty.push({ dirty: true, revision: "r2" });
  f.answers.push(json(200, pending("r2")));
  await f.tick();
  assert.equal(f.store.now().review?.revision, "r2", "staged again (by Workshop or a program): read again");
  f.dirty.push({ dirty: false, revision: "r3" });
  await f.tick();
  assert.equal(f.store.now().review, null, "nothing staged: no review kept");
  assert.equal(f.sent.length, 2);
  stop();
});

test("s20_6_s2_8_a_review_that_cannot_be_read_is_not_asked_again_until_staged_again", async () => {
  const f = fake();
  f.dirty.push({ dirty: true, revision: "r1" });
  f.answers.push(json(500, { error: { message: "gateway.toml.next could not be read", type: "server_error", code: "pending_config_error" } }));
  const stop = f.store.watch(() => undefined);
  await settle();
  assert.deepEqual(f.told, ["report 500"]);
  f.dirty.push({ dirty: true, revision: "r1" });
  await f.tick();
  assert.equal(f.sent.length, 1, "the same revision: not read, so a closed notice stays closed");
  f.dirty.push({ dirty: true, revision: "r2" });
  f.answers.push(json(200, pending("r2")));
  await f.tick();
  assert.equal(f.sent.length, 2, "staged again: read again");
  assert.equal(f.store.now().review?.revision, "r2");
  stop();
});

test("s20_20_d452_the_staged_edits_connections_and_when_they_are_not_known_yet", () => {
  const base: Changes = { known: true, dirty: false, busy: null, restart: false, review: null };
  const review = (config: Record<string, unknown> | null) => ({ pending: true, revision: "r2", restartRequired: false, fileChanged: false, config, rows: [] });
  assert.equal(stagedOf({ ...base, known: false }), undefined, "no dirty check read yet");
  assert.equal(stagedOf(base), null, "nothing staged");
  assert.equal(stagedOf({ ...base, review: review({ endpoint: [{ id: "groq" }] }) }), null, "an old review when nothing is staged");
  assert.equal(stagedOf({ ...base, dirty: true }), undefined, "staged, the review not read yet");
  assert.deepEqual(stagedOf({ ...base, dirty: true, review: review({ endpoint: [{ id: "groq" }, { id: "openai" }] }) }), ["groq", "openai"]);
  assert.deepEqual(stagedOf({ ...base, dirty: true, review: review(null) }), []);
});
