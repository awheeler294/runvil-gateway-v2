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
  const sources: Sources = {
    library: library.store,
    memory: memory.store,
    loads: loads.store,
    load: (name) => sent.push(`load ${name}`),
    unload: (name) => sent.push(`unload ${name}`),
    info(name) {
      asked.push(name);
      return new Promise((done) => infos.set(name, done));
    },
  };
  const views: LocalView[] = [];
  const local = openLocal(sources, (view) => views.push(view));
  return { clock, library, memory, loads, asked, infos, sent, views, local, last: () => views.at(-1) };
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
