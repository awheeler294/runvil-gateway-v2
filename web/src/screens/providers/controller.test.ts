// Add a model, Remote's controller (controller.ts; S-20.19, S-20.20) on
// fake stores: what the screen shows as the sheet and the connections
// change, the chips, choosing a provider, the type and family boxes, the
// ticks kept per provider, the snapshots opened, Refresh only when it can
// run, and every watch stopped when the screen closes. Then connecting
// (S-20.20, S-16.27, S-16.28, S-16.32, S-20.29, decisions 452, 455 and
// 483): "＋ Add selected" opening the key box or sending only the models,
// Connect with an empty box, Connect staging (the box closes, the ticks
// clear), the typed key kept only on a 412, refusals under the key box
// when it is open and as a red notice otherwise, a provider with no
// OpenAI-style address refused at once in the panel, and Remove asking
// first, then staging. The key goes only into the call's body.
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type ConnectBody, type Effect, type ProvidersView, type SheetView, type Sources, type StageOutcome, openProviders } from "./controller.ts";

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
  const staged = fakeStore<readonly string[] | null | undefined>(null);
  const sources: Sources = {
    sheet: sheetStore.store,
    endpoints: effect.store,
    staged: staged.store,
    readStaged: () => Promise.resolve(null),
    refresh: () => void (refreshes += 1),
    connect: () => Promise.resolve({ kind: "failed" }),
    remove: () => Promise.resolve({ kind: "failed" }),
    notify: () => undefined,
  };
  const shown: ProvidersView[] = [];
  const screen = openProviders(sources, (view) => shown.push(view));
  return { sheetStore, effect, staged, screen, shown, view: () => shown.at(-1), refreshes: () => refreshes };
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

test("s20_19_s20_20_ticks_are_kept_per_provider", () => {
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
  assert.deepEqual([f.sheetStore.watchers(), f.effect.watchers(), f.staged.watchers()], [1, 1, 1]);
  f.screen.stop();
  assert.deepEqual([f.sheetStore.watchers(), f.effect.watchers(), f.staged.watchers()], [0, 0, 0]);
  const count = f.shown.length;
  f.screen.choose("groq");
  f.sheetStore.set(READY);
  assert.equal(f.shown.length, count, "nothing is shown after closing");
  f.screen.refresh();
  assert.equal(f.refreshes(), 1);
});

// Connecting, adding models and removing (16.7).

const CONNECT_SHEET: SheetView = {
  phase: "ready",
  message: null,
  refreshing: false,
  sheet: {
    generatedAt: "2026-11-24T19:03:46Z",
    providers: [
      { name: "groq", displayName: "Groq", tier: "subprime", status: "ok", openaiBaseUrl: "https://api.groq.com/openai/v1", models: [model("llama"), model("qwen")] },
      { name: "openai", displayName: "OpenAI", tier: "prime", status: "ok", openaiBaseUrl: "https://api.openai.com/v1", models: [model("gpt"), model("mini")] },
      { name: "soniox", displayName: "Soniox", tier: "niche", status: "ok", openaiBaseUrl: null, models: [model("stt", { kind: "transcription" })] },
      { name: "anthropic", displayName: "Anthropic", tier: "prime", status: "ok", openaiBaseUrl: null, models: [model("claude-a"), model("claude-b")] },
    ],
  },
};

const OPENAI_IN_EFFECT: Effect = { supported: {}, rows: [{ id: "openai", status: "set", models: [{ upstream: "gpt" }] }] };

/** A typed key the tests look for everywhere it must never be. */
const KEY = "gsk_secret_never_shown_9b2c";

function connecting(effect: Effect = { supported: {}, rows: [] }) {
  const sheet = fakeStore(CONNECT_SHEET);
  const endpoints = fakeStore<Effect>(effect);
  const staged = fakeStore<readonly string[] | null | undefined>(null);
  const calls: { method: "POST" | "DELETE"; id: string; body: ConnectBody | null }[] = [];
  const notices: string[] = [];
  let answer: StageOutcome | Error = { kind: "staged" };
  let review: readonly string[] | null = null;
  let reads = 0;
  let reading: Promise<void> | null = null;
  const sources: Sources = {
    sheet: sheet.store,
    endpoints: endpoints.store,
    staged: staged.store,
    async readStaged() {
      reads += 1;
      if (reading !== null) {
        await reading;
      }
      return review;
    },
    refresh: () => undefined,
    connect(id, body) {
      calls.push({ method: "POST", id, body });
      return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer);
    },
    remove(id) {
      calls.push({ method: "DELETE", id, body: null });
      return answer instanceof Error ? Promise.reject(answer) : Promise.resolve(answer);
    },
    notify: (text) => void notices.push(text),
  };
  const shown: ProvidersView[] = [];
  const screen = openProviders(sources, (view) => shown.push(view));
  const panel = () => {
    const now = shown.at(-1)?.panel;
    assert.ok(now !== undefined && now !== null);
    return now;
  };
  return {
    sheet,
    endpoints,
    staged,
    screen,
    shown,
    panel,
    calls,
    notices,
    answer: (next: StageOutcome | Error) => void (answer = next),
    review: (next: readonly string[] | null) => void (review = next),
    reads: () => reads,
    /** Holds the next reads of the review until the returned release. */
    holdReads() {
      let release: () => void = () => undefined;
      reading = new Promise<void>((resolve) => {
        release = resolve;
      });
      return () => {
        reading = null;
        release();
      };
    },
  };
}

test("s20_20_s20_29_add_selected_opens_the_key_box_and_connect_stages_with_the_key_only_in_the_body", async () => {
  const f = connecting();
  f.screen.choose("groq");
  assert.equal(f.panel().canAdd, false, "nothing ticked");
  f.screen.tick("llama", true);
  assert.equal(f.panel().canAdd, true);
  await f.screen.add();
  assert.deepEqual(f.calls, [], "nothing sent before the key");
  assert.deepEqual(f.panel().keyBox, {
    label: "Groq API key",
    placeholder: "Paste your Groq API key",
    note: "The key is kept by the Gateway, encrypted, and never shown again.",
    message: null,
  });
  assert.equal(await f.screen.connect("   "), "clear");
  assert.equal(f.panel().keyBox?.message, "Enter a key to connect.");
  assert.deepEqual(f.calls, []);

  assert.equal(await f.screen.connect(KEY), "clear", "the box is cleared when the answer comes");
  assert.deepEqual(f.calls, [{ method: "POST", id: "groq", body: { base_url: "https://api.groq.com/openai/v1", api_key: KEY, models: ["llama"] } }]);
  assert.equal(f.panel().keyBox, null, "the box closes");
  assert.equal(f.panel().add, "＋ Add selected (0 of 2)", "the ticks clear");
  assert.equal(f.panel().keySet, false, "✓ Key set only once applied");
  assert.equal(f.notices.length, 0);
  assert.ok(
    f.shown.every((view) => !JSON.stringify(view).includes(KEY)),
    "the key is never in what the screen shows",
  );
});

test("s20_20_s16_27_d477_anthropic_opens_the_key_box_and_connects_with_no_address", async () => {
  const f = connecting({ supported: { anthropic: "anthropic", groq: "openai" }, rows: [] });
  f.screen.choose("anthropic");
  f.screen.tick("claude-b", true);
  await f.screen.add();
  assert.equal(f.panel().message, null, "no OpenAI-compatible refusal for Anthropic");
  assert.equal(f.panel().keyBox?.label, "Anthropic API key");
  assert.equal(await f.screen.connect(KEY), "clear");
  assert.deepEqual(f.calls, [{ method: "POST", id: "anthropic", body: { api_key: KEY, models: ["claude-b"] } }], "its built-in connection, in its own format");
  assert.equal(f.panel().keyBox, null);
});

test("s20_20_e1_2_a_412_keeps_the_typed_key_and_says_the_settings_changed", async () => {
  const f = connecting();
  f.screen.choose("groq");
  f.screen.tick("qwen", true);
  await f.screen.add();
  f.answer({ kind: "stale", message: "The settings changed since you opened this. Check your change and save again." });
  assert.equal(await f.screen.connect(KEY), "keep");
  assert.equal(f.panel().keyBox?.message, "The settings changed since you opened this. Check your change and save again.");
  assert.equal(f.panel().add, "＋ Add selected (1 of 2)", "the ticks stay");
  assert.equal(f.notices.length, 0, "shown under the key box, not as a notice");
});

test("s20_20_s16_27_d455_a_refusal_shows_under_the_open_key_box_and_the_box_is_cleared", async () => {
  const f = connecting();
  f.screen.choose("groq");
  f.screen.tick("qwen", true);
  await f.screen.add();
  f.answer({ kind: "refused", refusal: { status: 400, code: "malformed_request", message: "an API key is needed to connect this provider", problems: [] } });
  assert.equal(await f.screen.connect(KEY), "clear");
  assert.equal(f.panel().keyBox?.message, "an API key is needed to connect this provider");
  assert.equal(f.notices.length, 0);
  f.screen.cancel();
  assert.equal(f.panel().keyBox, null, "Cancel closes the box");
  assert.equal(f.panel().add, "＋ Add selected (1 of 2)");
  f.answer({ kind: "failed" });
  await f.screen.add();
  assert.equal(await f.screen.connect(KEY), "clear", "cleared on any answer");
  assert.equal(f.panel().keyBox?.message, null, "a failed call's reason is already shown by the page (S-20.6)");
});

test("s20_20_d452_a_connected_provider_gets_only_the_models_and_a_refusal_is_a_red_notice", async () => {
  const f = connecting(OPENAI_IN_EFFECT);
  f.screen.choose("openai");
  f.screen.tick("mini", true);
  f.answer({ kind: "refused", refusal: { status: 422, code: "config_write_rejected", message: "`openai/mini`: context is required", problems: [] } });
  await f.screen.add();
  assert.deepEqual(f.calls, [{ method: "POST", id: "openai", body: { models: ["mini"] } }]);
  assert.equal(f.panel().keyBox, null, "no key box for a connected provider");
  assert.deepEqual(f.notices, ["`openai/mini`: context is required"]);
  assert.equal(f.panel().add, "＋ Add selected (1 of 2)", "nothing staged: the ticks stay");
  f.answer({ kind: "staged" });
  await f.screen.add();
  assert.equal(f.panel().add, "＋ Add selected (0 of 2)");

  // Staged but not applied yet: connected for the next "＋ Add selected" (decision 452).
  f.screen.choose("groq");
  f.staged.set(["groq", "openai"]);
  f.screen.tick("llama", true);
  await f.screen.add();
  assert.deepEqual(f.calls.at(-1), { method: "POST", id: "groq", body: { models: ["llama"] } });
  assert.equal(f.panel().keyBox, null);
});

test("s20_20_s16_32_a_provider_with_no_openai_style_address_is_refused_at_once_in_the_panel", async () => {
  const f = connecting();
  f.screen.choose("soniox");
  f.screen.tick("stt", true);
  await f.screen.add();
  assert.equal(f.panel().message, "Soniox has no OpenAI-compatible endpoint");
  assert.equal(f.panel().keyBox, null, "no key is asked for");
  assert.deepEqual([f.calls, f.notices], [[], []]);
  f.screen.choose("groq");
  assert.equal(f.panel().message, null, "another provider starts afresh");
});

test("s20_20_s16_28_remove_asks_first_in_the_panel_then_stages", async () => {
  const f = connecting(OPENAI_IN_EFFECT);
  f.screen.choose("groq");
  assert.equal(f.panel().remove, false, "not connected");
  f.screen.choose("openai");
  assert.equal(f.panel().remove, true);
  f.screen.askRemove();
  assert.equal(f.panel().question, "Remove OpenAI? Its key and its 1 model are removed when you apply the changes.");
  assert.deepEqual(f.calls, [], "nothing sent before the answer");
  f.screen.cancelRemove();
  assert.equal(f.panel().question, null);
  f.screen.askRemove();
  await f.screen.remove();
  assert.deepEqual(f.calls, [{ method: "DELETE", id: "openai", body: null }]);
  assert.equal(f.panel().question, null, "the question closes");
  f.staged.set([]);
  assert.equal(f.panel().remove, false, "its removal waits in the bar");

  f.staged.set(null);
  f.screen.askRemove();
  f.answer({ kind: "stale", message: "The settings changed since you opened this. Check your change and save again." });
  await f.screen.remove();
  f.screen.askRemove();
  f.answer({ kind: "refused", refusal: { status: 404, code: "endpoint_not_found", message: "no endpoint `openai`", problems: [] } });
  await f.screen.remove();
  assert.deepEqual(f.notices, ["The settings changed since you opened this. Check your change and save again.", "no endpoint `openai`"], "red notices");
});

test("s20_20_one_staging_at_a_time_and_choosing_another_provider_closes_the_box", async () => {
  const f = connecting();
  f.screen.choose("groq");
  f.screen.tick("llama", true);
  await f.screen.add();
  const first = f.screen.connect(KEY);
  assert.equal(f.panel().busy, true, "Connect, Cancel and Add wait for the answer");
  assert.equal(await f.screen.connect(KEY), "keep", "a second Connect meanwhile sends nothing and leaves the box alone");
  assert.equal(await first, "clear");
  assert.equal(f.calls.length, 1);
  assert.equal(f.panel().busy, false);

  f.screen.tick("qwen", true);
  await f.screen.add();
  assert.notEqual(f.panel().keyBox, null);
  f.screen.choose("openai");
  f.screen.choose("groq");
  assert.equal(f.panel().keyBox, null, "the box closed when another provider was chosen");
});

test("s20_20_d452_a_staged_edit_not_read_yet_is_read_before_deciding", async () => {
  // Something is staged but its review is not read yet: read it first.
  const f = connecting({ supported: {}, rows: [{ id: "groq", status: "set", models: [] }] });
  f.staged.set(undefined);
  f.review(["openai"]);
  f.screen.choose("groq");
  f.screen.tick("llama", true);
  await f.screen.add();
  assert.equal(f.reads(), 1);
  assert.notEqual(f.panel().keyBox, null, "groq's removal is staged: the key is asked for");
  assert.deepEqual(f.calls, []);
  f.screen.cancel();
  f.screen.choose("openai");
  f.screen.tick("mini", true);
  await f.screen.add();
  assert.deepEqual(f.calls, [{ method: "POST", id: "openai", body: { models: ["mini"] } }], "openai is staged: only the models");
  assert.equal(f.reads(), 2);
  f.staged.set(null);
  f.screen.tick("gpt", true);
  await f.screen.add();
  assert.equal(f.reads(), 2, "nothing read when known");
});

test("s20_29_a_call_that_throws_still_clears_the_key_box_and_ends_the_staging", async () => {
  const f = connecting();
  f.screen.choose("groq");
  f.screen.tick("llama", true);
  await f.screen.add();
  f.answer(new Error("broken"));
  assert.equal(await f.screen.connect(KEY), "clear");
  assert.equal(f.panel().busy, false);
  assert.equal(f.panel().keyBox?.message, null);
  f.screen.cancel();
  f.endpoints.set(OPENAI_IN_EFFECT);
  f.screen.choose("openai");
  f.screen.askRemove();
  await f.screen.remove();
  assert.equal(f.panel().busy, false, "a removal that throws ends too");
});

test("s20_20_a_second_add_while_the_review_is_read_starts_no_second_staging", async () => {
  const f = connecting({ supported: {}, rows: [{ id: "openai", status: "set", models: [] }] });
  f.staged.set(undefined);
  f.review(["openai"]);
  f.screen.choose("openai");
  f.screen.tick("mini", true);
  const release = f.holdReads();
  const first = f.screen.add();
  assert.equal(f.panel().busy, true, "busy while the review is read");
  const second = f.screen.add();
  release();
  await Promise.all([first, second]);
  assert.equal(f.reads(), 1);
  assert.deepEqual(f.calls, [{ method: "POST", id: "openai", body: { models: ["mini"] } }], "one staging");
  assert.equal(f.panel().busy, false);
});
