// The Local screen's controller (controller.ts) on fake stores whose
// timers the test counts: what the screen shows as the list, the memory
// and the loads change; model-info asked once per selection; the filters;
// Load and Unload; and, when the screen closes, every watch stopped and no
// timer left (S-20.9 to S-20.11, OVERNIGHT-DECISIONS.md entry 3). Node's
// own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type LocalView, type Sources, openLocal } from "./controller.ts";

/** A fake store: its value, its watchers, and a timer while watched. */
function fakeStore<T>(initial: T, clock: { timers: number }) {
  let value = initial;
  const watchers = new Set<(now: T) => void>();
  return {
    store: {
      now: () => value,
      watch(watcher: (now: T) => void) {
        const own = (now: T): void => watcher(now);
        if (watchers.size === 0) {
          clock.timers += 1;
        }
        watchers.add(own);
        own(value);
        return () => {
          if (watchers.delete(own) && watchers.size === 0) {
            clock.timers -= 1;
          }
        };
      },
    },
    set(next: T) {
      value = next;
      for (const watcher of [...watchers]) {
        watcher(value);
      }
    },
    watchers: () => watchers.size,
  };
}

const row = (name: string, more: Record<string, unknown> = {}) => ({
  name,
  title: name,
  author: "Qwen",
  quant: "Q4_K_M",
  repo: null,
  downloaded: true,
  sizeBytes: 1e9,
  state: "unloaded",
  error: null,
  loaded: false,
  removable: true,
  file: null,
  ...more,
});

function setup() {
  const clock = { timers: 0 };
  const library = fakeStore<{ known: boolean; rows: ReturnType<typeof row>[] }>({ known: false, rows: [] }, clock);
  const memory = fakeStore({ card: null as null, ramFree: 8e9 as number | undefined }, clock);
  const loads = fakeStore<Record<string, { kind: "unload" }>>({}, clock);
  const asked: string[] = [];
  const infos = new Map<string, (value: { vision: boolean; context: number | null } | undefined) => void>();
  const sent: string[] = [];
  const freed = new Map<string, (bytes: number) => void>();
  const freesAsked: string[] = [];
  const sources: Sources = {
    library: library.store,
    memory: memory.store,
    loads: loads.store,
    load: (name) => sent.push(`load ${name}`),
    unload: (name) => sent.push(`unload ${name}`),
    remove: (name, title) => sent.push(`remove ${name} ${title}`),
    frees(row) {
      freesAsked.push(row.name);
      return new Promise((done) => freed.set(row.name, done));
    },
    info(name) {
      asked.push(name);
      return new Promise((done) => infos.set(name, done));
    },
    revealBody: (row) => (row.repo === null ? null : JSON.stringify({ model: row.repo })),
    reveal(body) {
      revealed.push(body);
      return new Promise((done) => {
        answers.revealAnswer = done;
      });
    },
  };
  const revealed: string[] = [];
  const answers: { revealAnswer?: (opened: boolean) => void } = {};
  const views: LocalView[] = [];
  const local = openLocal(sources, (view) => views.push(view));
  return {
    clock,
    library,
    memory,
    loads,
    asked,
    infos,
    freed,
    freesAsked,
    sent,
    views,
    local,
    revealed,
    get revealAnswer() {
      return answers.revealAnswer;
    },
    last: () => views.at(-1),
  };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 5; i += 1) {
    await Promise.resolve();
  }
}

test("s20_9_s20_10_the_screen_shows_the_list_and_the_first_rows_details", async () => {
  const s = setup();
  assert.deepEqual(s.last(), { known: false, filter: "all", count: "0 models", rows: [], details: null });
  s.library.set({ known: true, rows: [row("a"), row("b", { downloaded: false, sizeBytes: 0 })] });
  assert.deepEqual(
    s.last()?.rows.map((one) => [one.name, one.selected]),
    [
      ["a", true],
      ["b", false],
    ],
  );
  assert.equal(s.last()?.count, "2 models");
  assert.equal(s.last()?.details?.name, "a");
  assert.deepEqual(s.last()?.details?.fit, { label: "CPU only", tone: "tight" });
  assert.deepEqual(s.asked, ["a"], "model-info asked for the selection");
  s.infos.get("a")?.({ vision: true, context: 8192 });
  await settle();
  assert.deepEqual(s.last()?.details?.tags, ["Vision", "8k context"]);
  s.local.stop();
});

test("s20_9_s20_10_a_selection_stays_while_listed_and_model_info_is_asked_once_per_selection", async () => {
  const s = setup();
  s.library.set({ known: true, rows: [row("a"), row("b")] });
  s.local.choose("b");
  assert.equal(s.last()?.details?.name, "b");
  s.library.set({ known: true, rows: [row("a"), row("b", { loaded: true, state: "ready" })] });
  assert.equal(s.last()?.details?.name, "b", "stays selected across a new list");
  assert.deepEqual(s.asked, ["a", "b"], "a new list does not ask again");
  s.infos.get("a")?.({ vision: true, context: null });
  await settle();
  assert.deepEqual(s.last()?.details?.tags, [], "a late answer for an earlier selection is not used");
  s.library.set({ known: true, rows: [row("a")] });
  assert.equal(s.last()?.details?.name, "a", "gone from the list: the first row");
  assert.deepEqual(s.asked, ["a", "b", "a"]);
  s.local.stop();
});

test("s20_9_the_filters_choose_the_rows_and_the_selection", () => {
  const s = setup();
  s.library.set({ known: true, rows: [row("a"), row("b", { downloaded: false, sizeBytes: 0 })] });
  s.local.filter("available");
  assert.deepEqual(s.last()?.rows.map((one) => one.name), ["b"]);
  assert.equal(s.last()?.count, "1 model");
  assert.equal(s.last()?.details?.name, "b");
  s.local.filter("downloaded");
  assert.deepEqual(s.last()?.rows.map((one) => one.name), ["a"]);
  s.library.set({ known: true, rows: [row("b", { downloaded: false, sizeBytes: 0 })] });
  assert.equal(s.last()?.details, null, "nothing to show");
  s.local.stop();
});

test("s20_11_the_buttons_load_and_unload_the_selected_model", () => {
  const s = setup();
  s.library.set({ known: true, rows: [row("a"), row("b", { loaded: true, state: "ready" })] });
  s.local.press("load");
  s.local.choose("b");
  s.local.press("unload");
  assert.deepEqual(s.sent, ["load a", "unload b"]);
  s.loads.set({ b: { kind: "unload" } });
  assert.deepEqual(s.last()?.details?.button, { label: "✓ Loaded", does: null });
  s.local.stop();
});

test("s20_5_when_the_screen_closes_every_watch_stops_and_no_timer_remains", async () => {
  const s = setup();
  assert.equal(s.clock.timers, 3, "the list, the memory and the loads run while the screen shows");
  s.library.set({ known: true, rows: [row("a")] });
  const shown = s.views.length;
  s.local.stop();
  s.local.stop();
  assert.equal(s.clock.timers, 0, "no timer remains after the screen closed");
  assert.equal(s.library.watchers() + s.memory.watchers() + s.loads.watchers(), 0);
  s.library.set({ known: true, rows: [row("b")] });
  s.infos.get("a")?.({ vision: true, context: 1 });
  await settle();
  s.local.press("load");
  assert.equal(s.views.length, shown, "a closed screen draws nothing more");
  assert.deepEqual(s.sent, [], "and sends nothing");
});

test("s20_12_s20_13_remove_asks_first_with_what_it_frees_and_cancel_sends_nothing", async () => {
  const s = setup();
  s.library.set({ known: true, rows: [row("a", { title: "Alpha", quant: "Q8_0" }), row("b", { removable: false }), row("c", { downloaded: false, removable: false })] });
  assert.deepEqual(s.freesAsked, ["a"], "asked once for the downloaded, removable selection");
  assert.deepEqual(s.last()?.details?.remove, { label: "Remove from disk", does: null }, "not before the number is known");
  s.freed.get("a")?.(0.6e9);
  await settle();
  assert.equal(s.last()?.details?.frees, "Frees 0.6 GB");
  s.local.press("remove");
  assert.equal(s.last()?.details?.confirm, "Remove Alpha Q8_0 from disk? This frees 0.6 GB.");
  s.local.press("cancel-remove");
  assert.equal(s.last()?.details?.confirm, null);
  s.local.press("confirm-remove");
  assert.deepEqual(s.sent, [], "nothing sent without the question");
  s.local.press("remove");
  s.local.press("confirm-remove");
  assert.deepEqual(s.sent, ["remove a Alpha"]);
  assert.equal(s.last()?.details?.confirm, null);
  // A new selection closes the question; a greyed one asks nothing.
  s.local.press("remove");
  s.local.choose("b");
  assert.equal(s.last()?.details?.confirm, null);
  assert.equal(s.last()?.details?.removeNote, "Stored outside the Gateway's models folder; not removed here.");
  s.local.choose("c");
  assert.deepEqual(s.last()?.details?.remove, { label: "Remove from disk", does: null }, "greyed, not hidden");
  assert.deepEqual(s.freesAsked, ["a"]);
  s.local.choose("a");
  assert.equal(s.last()?.details?.confirm, null, "the question does not come back by itself");
  s.local.stop();
});

test("s20_34_show_in_explorer_sends_the_selections_body_and_says_when_it_opened", async () => {
  const s = setup();
  s.library.set({ known: true, rows: [row("a", { repo: "Org/A-GGUF:Q4_K_M" }), row("b")] });
  assert.deepEqual(s.last()?.details?.reveal, { label: "Show in Explorer", does: "reveal" });
  s.local.press("reveal");
  assert.deepEqual(s.revealed, [JSON.stringify({ model: "Org/A-GGUF:Q4_K_M" })]);
  assert.deepEqual(s.last()?.details?.reveal, { label: "Show in Explorer", does: null }, "waits for the answer");
  s.local.press("reveal");
  assert.equal(s.revealed.length, 1, "not sent twice");
  s.revealAnswer?.(true);
  await settle();
  assert.equal(s.last()?.details?.revealed, "File Explorer opened at the model’s file.");
  s.local.choose("b");
  assert.equal(s.last()?.details?.revealed, null, "a new selection clears it");
  assert.equal(s.last()?.details?.reveal, null, "no body for b: not offered");
  s.local.press("reveal");
  assert.equal(s.revealed.length, 1);
  s.local.choose("a");
  s.local.press("reveal");
  s.revealAnswer?.(false);
  await settle();
  assert.equal(s.last()?.details?.revealed, null, "a refusal is shown by the page's notice, not here");
  assert.deepEqual(s.last()?.details?.reveal, { label: "Show in Explorer", does: "reveal" });
  s.local.stop();
});
