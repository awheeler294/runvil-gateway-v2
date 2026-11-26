// Add a model, Remote's controller (controller.ts; S-20.19, S-20.20) on
// fake stores: what the screen shows as the sheet and the connections
// change, the chips, choosing a provider, the type and family boxes, the
// ticks kept per provider, the snapshots opened, Refresh only when it can
// run, nothing staged, and every watch stopped when the screen closes.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Effect, type ProvidersView, type SheetView, type Sources, openProviders } from "./controller.ts";

/** A fake store: its value and its watchers. */
function fakeStore<T>(initial: T) {
  let value = initial;
  const watchers = new Set<(now: T) => void>();
  return {
    store: {
      now: () => value,
      watch(watcher: (now: T) => void) {
        const own = (now: T): void => watcher(now);
        watchers.add(own);
        own(value);
        return () => {
          watchers.delete(own);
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

const model = (id: string, more: Record<string, unknown> = {}) => ({
  id,
  displayName: id,
  family: null,
  variantOf: null,
  variant: null,
  kind: "chat",
  context: 32_768,
  releasedAt: null,
  images: false,
  pdf: false,
  audio: false,
  tools: false,
  thinking: false,
  ...more,
});

const READY: SheetView = {
  phase: "ready",
  message: null,
  refreshing: false,
  sheet: {
    generatedAt: "2026-11-24T19:03:46Z",
    providers: [
      {
        name: "groq",
        displayName: "Groq",
        tier: "subprime",
        status: "ok",
        openaiBaseUrl: "https://api.groq.com/openai/v1",
        models: [
          model("llama-4-scout", { family: "llama-4", releasedAt: "2026-04-05" }),
          model("qwen3-32b", { family: "qwen3", releasedAt: "2026-05-01" }),
          model("qwen3-32b-0501", { family: "qwen3", variantOf: "qwen3-32b", variant: "0501" }),
          model("whisper", { kind: "transcription", family: "whisper" }),
        ],
      },
      { name: "openai", displayName: "OpenAI", tier: "prime", status: "ok", openaiBaseUrl: "https://api.openai.com/v1", models: [model("gpt-5.2")] },
    ],
  },
};

function setup(sheet: SheetView = { phase: "unknown", sheet: null, message: null, refreshing: false }) {
  const sheetStore = fakeStore(sheet);
  const effect = fakeStore<Effect>({ supported: {}, rows: [] });
  let refreshes = 0;
  const sources: Sources = { sheet: sheetStore.store, endpoints: effect.store, refresh: () => void (refreshes += 1) };
  const shown: ProvidersView[] = [];
  const screen = openProviders(sources, (view) => shown.push(view));
  return { sheetStore, effect, screen, shown, view: () => shown.at(-1), refreshes: () => refreshes };
}

test("s20_19_the_screen_follows_the_sheet_and_the_connections", () => {
  const f = setup();
  assert.equal(f.view()?.note, "Loading the cloud model sheet…");
  f.sheetStore.set(READY);
  assert.deepEqual(f.view()?.rows.map((row) => row.name), ["groq", "openai"]);
  f.screen.choose("groq");
  assert.equal(f.view()?.panel?.keySet, false);
  f.effect.set({ supported: {}, rows: [{ id: "groq", status: "set", models: [{ upstream: "qwen3-32b" }] }] });
  assert.equal(f.view()?.panel?.keySet, true, "✓ Key set once it is in effect");
  assert.equal(f.view()?.panel?.rows?.find((row) => row.id === "qwen3-32b")?.added, true);
});

test("s20_19_chips_choosing_the_type_and_family_boxes_and_snapshots", () => {
  const f = setup(READY);
  f.screen.bucket("transcription");
  assert.deepEqual(f.view()?.rows.map((row) => row.name), ["groq"]);
  f.screen.choose("groq");
  assert.equal(f.view()?.panel?.kind, "transcription", "the chip picks the type");
  f.screen.bucket(null);
  f.screen.kind("chat");
  f.screen.family("qwen3");
  assert.deepEqual(f.view()?.panel?.rows?.map((row) => row.id), ["qwen3-32b"]);
  f.screen.snapshots("qwen3-32b");
  assert.deepEqual(f.view()?.panel?.rows?.map((row) => row.label), ["qwen3-32b", "0501"]);
  f.screen.snapshots("qwen3-32b");
  assert.deepEqual(f.view()?.panel?.rows?.map((row) => row.label), ["qwen3-32b"], "closed again");
  f.screen.kind("transcription");
  assert.equal(f.view()?.panel?.family, null, "a new type shows all its families");
  f.screen.choose("openai");
  assert.deepEqual([f.view()?.panel?.kind, f.view()?.panel?.family], ["chat", null], "a new provider starts afresh");
});

test("s20_19_s20_20_ticks_are_kept_per_provider_and_nothing_is_staged", () => {
  const f = setup(READY);
  f.screen.choose("groq");
  f.screen.tick("llama-4-scout", true);
  f.screen.tick("whisper", true);
  assert.equal(f.view()?.panel?.add, "＋ Add selected (2 of 4)");
  f.screen.tick("whisper", false);
  assert.equal(f.view()?.panel?.add, "＋ Add selected (1 of 4)");
  f.screen.choose("openai");
  assert.equal(f.view()?.panel?.add, "＋ Add selected (0 of 1)");
  f.screen.choose("groq");
  assert.equal(f.view()?.panel?.add, "＋ Add selected (1 of 4)", "the ticks stay with their provider");
  assert.equal(f.view()?.panel?.rows?.find((row) => row.id === "llama-4-scout")?.ticked, true);
  assert.deepEqual(Object.keys(f.screen).sort(), ["bucket", "choose", "family", "kind", "refresh", "snapshots", "stop", "tick"], "no way to stage yet (16.7)");
});

test("s20_19_refresh_runs_only_when_it_can_and_closing_stops_every_watch", () => {
  const f = setup();
  f.screen.refresh();
  assert.equal(f.refreshes(), 0, "not while the sheet is still being read");
  f.sheetStore.set({ phase: "missing", sheet: null, message: "no sheet", refreshing: false });
  f.screen.refresh();
  assert.equal(f.refreshes(), 1);
  f.sheetStore.set({ ...READY, refreshing: true });
  f.screen.refresh();
  assert.equal(f.refreshes(), 1, "one at a time");
  assert.deepEqual([f.sheetStore.watchers(), f.effect.watchers()], [1, 1]);
  f.screen.stop();
  assert.deepEqual([f.sheetStore.watchers(), f.effect.watchers()], [0, 0]);
  const count = f.shown.length;
  f.screen.choose("groq");
  f.sheetStore.set(READY);
  assert.equal(f.shown.length, count, "nothing is shown after closing");
  f.screen.refresh();
  assert.equal(f.refreshes(), 1);
});
