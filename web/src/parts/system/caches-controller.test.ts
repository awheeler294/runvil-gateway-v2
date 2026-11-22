// The Caches card's controller (caches-controller.ts, S-20.33) on fake
// routes: the rows in the sketch's order (the Gateway's own first) with
// size, folders, entry count and reason; tick boxes only where the Gateway
// says a cache can be cleared, the models folder never ticked for you;
// Refresh with `refresh=1`; a Hugging Face row's contents; Clear asking
// first, listing what goes, then sending the ticked keys and saying what was
// freed and any errors; and, when closed, no late answer used. Node's own
// test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type CachesDeps, type CachesView, type ClearReply, openCaches } from "./caches-controller.ts";

const OTHER = "This cache belongs to another program; the Gateway only clears its own.";
const HF = "The Gateway never deletes from the Hugging Face cache.";
const LLAMA = "The Gateway never clears its llama.cpp install.";

function row(key: string, group: string, more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    key,
    group,
    opt_in: false,
    paths: [`C:\\c\\${key}`],
    measured_paths: [`C:\\c\\${key}`],
    size_bytes: 0,
    entry_count: 0,
    system_disk_bytes: null,
    present: true,
    clearable: false,
    clear_size_bytes: 0,
    clear_entry_count: 0,
    blocked_reason: null,
    ...more,
  };
}

function list(more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    caches: [
      row("uv", "packages", { size_bytes: 1_300_000_000, entry_count: 6, blocked_reason: OTHER }),
      row("vllm", "compile", { present: false, paths: [], measured_paths: [], blocked_reason: OTHER }),
      row("hf_hub", "models", { opt_in: true, size_bytes: 61_400_000_000, entry_count: 3, blocked_reason: HF }),
      row("gateway_models", "gateway", { opt_in: true, clearable: true, size_bytes: 38_200_000_000, clear_size_bytes: 38_000_000_000, entry_count: 4 }),
      row("gateway_runtime", "gateway", { clearable: true, size_bytes: 612_000_000, clear_size_bytes: 600_000_000, entry_count: 2 }),
      row("gateway_llama_cpp", "gateway", { opt_in: true, size_bytes: 188_000_000, entry_count: 1, blocked_reason: LLAMA }),
    ],
    total_bytes: 101_500_000_000,
    clearable_bytes: 600_000_000,
    free_bytes: 112_000_000_000,
    total_disk_bytes: 511_000_000_000,
    refreshing: false,
    ...more,
  };
}

function setup(first: unknown) {
  const asked: string[] = [];
  const answers = { list: first, entries: undefined as unknown, clear: "refused" as ClearReply };
  // While `hold`, each call of the kind named waits for the test to answer it.
  const control = { hold: null as "list" | "clear" | "entries" | null, held: [] as ((value: unknown) => void)[] };
  const answer = (kind: "list" | "clear" | "entries", value: unknown): Promise<unknown> =>
    control.hold === kind ? new Promise((done) => control.held.push(done)) : Promise.resolve(value);
  const deps: CachesDeps = {
    list(refresh) {
      asked.push(refresh ? "refresh" : "list");
      return answer("list", answers.list);
    },
    entries(key) {
      asked.push(`entries ${key}`);
      return answer("entries", answers.entries);
    },
    clear(body) {
      asked.push(`clear ${body}`);
      return answer("clear", answers.clear) as Promise<ClearReply>;
    },
  };
  const views: CachesView[] = [];
  const card = openCaches(deps, (view) => views.push(view));
  return { asked, answers, control, card, views, last: () => views.at(-1) };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) {
    await Promise.resolve();
  }
}

test("s20_33_s19_36_the_rows_show_the_gateways_own_first_with_size_folders_count_and_reason", async () => {
  const s = setup(list());
  assert.equal(s.last()?.known, false);
  assert.equal(s.last()?.status, "Measuring the caches…");
  assert.deepEqual(s.asked, ["list"]);
  await settle();
  const view = s.last();
  assert.equal(view?.known, true);
  assert.equal(view?.status, null);
  assert.equal(view?.free, "Free space: 112.0 GB");
  assert.equal(view?.total, "101.5 GB");
  assert.equal(view?.refreshing, null);
  assert.equal(view?.canClear, false);
  // The Gateway's own rows first, then the Hugging Face rows, then the rest;
  // a row with no folder is left out.
  assert.deepEqual(
    view?.rows.map((one) => [one.key, one.name, one.size, one.count, one.tickable, one.reason, one.contentsButton]),
    [
      ["gateway_models", "Models folder (Gateway downloads)", "38.2 GB", "4 entries", true, null, null],
      ["gateway_runtime", "Runtime files (Gateway)", "612 MB", "2 entries", true, null, null],
      ["gateway_llama_cpp", "llama.cpp install (Gateway)", "188 MB", "1 entry", false, LLAMA, null],
      ["hf_hub", "Hugging Face cache", "61.4 GB", "3 entries", false, HF, "Contents"],
      ["uv", "uv (Python packages)", "1.3 GB", "6 entries", false, OTHER, null],
    ],
  );
  assert.deepEqual(view?.rows[0]?.paths, ["C:\\c\\gateway_models"]);
  // The models folder is never ticked for you, and says what clearing it does.
  assert.deepEqual(
    view?.rows.map((one) => [one.ticked, one.warning]),
    [
      [false, "Never ticked for you. Clearing it deletes every model in it, files you put there by hand included."],
      [false, null],
      [false, null],
      [false, null],
      [false, null],
    ],
  );
});

test("s20_33_s19_35_a_clearable_row_the_gateway_blocks_shows_its_reason_and_cannot_be_ticked", async () => {
  const blocked = "Cache root is a symlink: C:\\c\\gateway_runtime";
  const answer = list();
  (answer["caches"] as Record<string, unknown>[])[4] = row("gateway_runtime", "gateway", { clearable: true, blocked_reason: blocked });
  const s = setup(answer);
  await settle();
  const runtime = s.last()?.rows.find((one) => one.key === "gateway_runtime");
  assert.equal(runtime?.tickable, false);
  assert.equal(runtime?.reason, blocked);
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  s.card.press({ does: "tick", key: "uv", on: true });
  assert.equal(s.last()?.canClear, false);
  s.card.press({ does: "clear" });
  assert.equal(s.last()?.question, null);
});

test("s20_33_s19_36_refresh_asks_with_refresh_and_a_row_still_measured_is_said", async () => {
  const s = setup(list());
  await settle();
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  s.control.hold = "list";
  s.card.press({ does: "refresh" });
  s.card.press({ does: "refresh" });
  assert.equal(s.last()?.busy, true);
  assert.equal(s.last()?.refreshButton, "Measuring…");
  assert.deepEqual(s.asked, ["list", "refresh"], "one ask while one is out");
  // The runtime folder can no longer be cleared: its tick goes.
  const later = list({ refreshing: true });
  (later["caches"] as Record<string, unknown>[])[4] = row("gateway_runtime", "gateway", { size_bytes: 5_000_000 });
  s.control.held.shift()?.(later);
  await settle();
  const view = s.last();
  assert.equal(view?.busy, false);
  assert.equal(view?.refreshButton, "Refresh");
  assert.equal(view?.rows.find((one) => one.key === "gateway_runtime")?.size, "5 MB");
  assert.equal(view?.refreshing, "Some caches are still being measured; Refresh shows their newest sizes.");
  assert.equal(view?.canClear, false);
});

test("s20_33_a_list_that_cannot_be_read_says_so_and_refresh_asks_again", async () => {
  const s = setup(undefined);
  await settle();
  assert.equal(s.last()?.known, false);
  assert.equal(s.last()?.status, "The cache sizes could not be read.");
  s.answers.list = list({ caches: [] });
  s.card.press({ does: "refresh" });
  await settle();
  assert.equal(s.last()?.status, "No caches were found on this computer.");
  assert.deepEqual(s.asked, ["list", "refresh"]);
});

test("s20_33_s19_37_a_hugging_face_row_opens_its_contents_and_says_when_cut_short", async () => {
  const s = setup(list());
  await settle();
  s.answers.entries = {
    entries: [
      { name: "models--Qwen--Qwen3-8B-GGUF", path: "C:\\hub\\models--Qwen--Qwen3-8B-GGUF", size_bytes: 5_027_782_656 },
      { name: "version.txt", path: "C:\\hub\\version.txt", size_bytes: 1 },
    ],
    truncated: true,
  };
  s.card.press({ does: "contents", key: "uv" });
  s.card.press({ does: "contents", key: "hf_hub" });
  const hub = () => s.last()?.rows.find((one) => one.key === "hf_hub");
  assert.deepEqual(hub()?.contents, { items: [], lines: ["Reading its contents…"] });
  await settle();
  assert.deepEqual(hub()?.contents, {
    items: [
      { name: "models--Qwen--Qwen3-8B-GGUF", path: "C:\\hub\\models--Qwen--Qwen3-8B-GGUF", size: "5.0 GB" },
      { name: "version.txt", path: "C:\\hub\\version.txt", size: "0 KB" },
    ],
    lines: ["Measuring ran out of time, so this list or some sizes are short."],
  });
  assert.equal(hub()?.contentsButton, "Hide");
  s.card.press({ does: "contents", key: "hf_hub" });
  assert.equal(hub()?.contents, null);
  assert.equal(hub()?.contentsButton, "Contents");
  s.card.press({ does: "contents", key: "hf_hub" });
  await settle();
  assert.deepEqual(s.asked, ["list", "entries hf_hub"], "asked once; uv has no contents");

  // After Refresh the contents are asked again; one that fails says so.
  s.card.press({ does: "refresh" });
  await settle();
  assert.equal(hub()?.contents, null);
  s.answers.entries = undefined;
  s.card.press({ does: "contents", key: "hf_hub" });
  await settle();
  assert.deepEqual(hub()?.contents, { items: [], lines: ["Its contents could not be read."] });
  s.answers.entries = { entries: [], truncated: false };
  s.card.press({ does: "contents", key: "hf_hub" });
  s.card.press({ does: "contents", key: "hf_hub" });
  await settle();
  assert.deepEqual(hub()?.contents, { items: [], lines: ["Nothing in it."] });
  assert.deepEqual(s.asked, ["list", "entries hf_hub", "refresh", "entries hf_hub", "entries hf_hub"]);
});

test("s20_33_s19_38_clear_asks_first_lists_what_goes_and_sends_the_ticked_keys", async () => {
  const s = setup(list());
  await settle();
  s.card.press({ does: "clear" });
  assert.equal(s.last()?.question, null, "nothing ticked, nothing asked");
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  assert.equal(s.last()?.canClear, true);
  assert.equal(s.last()?.rows.find((one) => one.key === "gateway_runtime")?.ticked, true);
  s.card.press({ does: "clear" });
  assert.deepEqual(s.last()?.question, {
    text: "Delete these? This cannot be undone.",
    items: ["Runtime files (Gateway) (600 MB)"],
    note: null,
  });
  s.card.press({ does: "no" });
  assert.equal(s.last()?.question, null);

  // Ticking closes an open question; the models folder adds its note.
  s.card.press({ does: "clear" });
  s.card.press({ does: "tick", key: "gateway_models", on: true });
  assert.equal(s.last()?.question, null);
  s.card.press({ does: "clear" });
  assert.deepEqual(s.last()?.question, {
    text: "Delete these? This cannot be undone.",
    items: ["Models folder (Gateway downloads) (38.0 GB), files you put there by hand included", "Runtime files (Gateway) (600 MB)"],
    note: "Models named by their own path in the settings are kept.",
  });
  assert.equal(s.asked.filter((one) => one.startsWith("clear")).length, 0);

  s.control.hold = "clear";
  s.card.press({ does: "yes" });
  s.card.press({ does: "yes" });
  assert.equal(s.asked.filter((one) => one.startsWith("clear")).length, 1, "yes twice sends once");
  assert.deepEqual(s.asked.at(-1), `clear ${JSON.stringify({ keys: ["gateway_models", "gateway_runtime"] })}`);
  assert.equal(s.last()?.busy, true);
  assert.equal(s.last()?.question, null);
  assert.equal(s.last()?.canClear, false);
  s.card.press({ does: "refresh" });
  assert.equal(s.asked.filter((one) => one === "refresh").length, 0, "no refresh while clearing");

  const after = list();
  (after["caches"] as Record<string, unknown>[])[4] = row("gateway_runtime", "gateway", { clearable: true, size_bytes: 12_000_000 });
  s.control.held.shift()?.({
    ok: true,
    value: {
      results: [
        { key: "gateway_models", freed_bytes: 200_000_000, removed_entries: 1, errors: ["could not delete C:\\m\\x.gguf: Access is denied. (os error 5)"] },
        { key: "gateway_runtime", freed_bytes: 600_000_000, removed_entries: 1, errors: ["C:\\r\\llama-cpu-01 is in use"] },
      ],
      freed_bytes: 800_000_000,
      sizes: after,
    },
  });
  await settle();
  const view = s.last();
  assert.deepEqual(view?.outcome, {
    kind: "warn",
    lines: [
      "Freed 800 MB from 2 caches.",
      "Models folder (Gateway downloads): could not delete C:\\m\\x.gguf: Access is denied. (os error 5)",
      "Runtime files (Gateway): C:\\r\\llama-cpu-01 is in use",
    ],
  });
  assert.equal(view?.busy, false);
  assert.equal(view?.rows.find((one) => one.key === "gateway_runtime")?.size, "12 MB");
  assert.deepEqual(view?.rows.map((one) => one.ticked), [false, false, false, false, false]);
  assert.equal(view?.canClear, false);
  assert.equal(s.asked.filter((one) => one === "list").length, 1, "the answer's sizes are used");

  // Refresh drops what was said.
  s.card.press({ does: "refresh" });
  await settle();
  assert.equal(s.last()?.outcome, null);
});

/** Ticks the runtime folder and clears it; gives the setup. */
async function clearRuntime(answer: ClearReply) {
  const s = setup(list());
  await settle();
  s.answers.clear = answer;
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  s.card.press({ does: "clear" });
  s.card.press({ does: "yes" });
  await settle();
  return s;
}

test("s20_33_a_clear_without_a_usable_answer_clears_the_ticks_and_asks_the_sizes_again", async () => {
  // A refusal is shown by the page's calls as a notice; the card says nothing more.
  const refused = await clearRuntime("refused");
  assert.equal(refused.last()?.outcome, null);
  assert.equal(refused.last()?.question, null);
  assert.equal(refused.last()?.rows.find((one) => one.key === "gateway_runtime")?.ticked, false);
  assert.equal(refused.last()?.canClear, false);
  assert.deepEqual(refused.asked.slice(-1), ["list"]);

  // No answer (a time limit, the network, the bridge): the result is not known.
  const lost = await clearRuntime("unknown");
  assert.deepEqual(lost.last()?.outcome, { kind: "warn", lines: ["Clear's result is not known: it may still be running. The sizes were asked again."] });
  assert.equal(lost.last()?.rows.find((one) => one.key === "gateway_runtime")?.ticked, false);
  assert.deepEqual(lost.asked.slice(-1), ["list"]);
  assert.equal(lost.last()?.busy, false);

  // An answer that cannot be read counts as none.
  const odd = await clearRuntime({ ok: true, value: "odd" });
  assert.deepEqual(odd.last()?.outcome, lost.last()?.outcome);
  assert.deepEqual(odd.asked.slice(-1), ["list"]);

  const fine = await clearRuntime({
    ok: true,
    value: { results: [{ key: "gateway_runtime", freed_bytes: 600_000_000, removed_entries: 2, errors: [] }], freed_bytes: 600_000_000 },
  });
  assert.deepEqual(fine.last()?.outcome, { kind: "ok", lines: ["Freed 600 MB from 1 cache. No errors."] });
  assert.deepEqual(fine.asked.slice(-1), ["list"], "no sizes in the answer: the list is asked again");
});

test("s20_33_s19_49_a_row_being_measured_cannot_be_ticked_or_cleared_until_its_size_is_known", async () => {
  // The first measuring: sizes 0 with `refreshing`.
  const first = list({ refreshing: true });
  (first["caches"] as Record<string, unknown>[])[4] = row("gateway_runtime", "gateway", { clearable: true });
  const s = setup(first);
  await settle();
  const runtime = () => s.last()?.rows.find((one) => one.key === "gateway_runtime");
  assert.equal(runtime()?.tickable, true, "its box is shown");
  assert.equal(runtime()?.measuring, "Some caches are still being measured; Refresh shows their newest sizes.");
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  assert.equal(runtime()?.ticked, false);
  s.card.press({ does: "clear" });
  assert.equal(s.last()?.canClear, false);
  assert.equal(s.last()?.question, null);

  // Measured: it can be ticked; then measured again, the tick and question go.
  s.answers.list = list();
  s.card.press({ does: "refresh" });
  await settle();
  assert.equal(runtime()?.measuring, null);
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  assert.equal(runtime()?.ticked, true);
  s.answers.list = list({ refreshing: true });
  s.card.press({ does: "refresh" });
  await settle();
  assert.equal(runtime()?.ticked, false);
  assert.equal(s.last()?.canClear, false);
  s.card.press({ does: "clear" });
  s.card.press({ does: "yes" });
  assert.equal(s.asked.filter((one) => one.startsWith("clear")).length, 0, "nothing measured is cleared");

  // A clear's own sizes still being measured leave nothing ticked either.
  s.answers.list = list();
  s.card.press({ does: "refresh" });
  await settle();
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  s.answers.clear = { ok: true, value: { results: [], freed_bytes: 0, sizes: list({ refreshing: true }) } };
  s.card.press({ does: "clear" });
  s.card.press({ does: "yes" });
  await settle();
  assert.equal(runtime()?.measuring !== null && runtime()?.ticked === false, true);
});

test("s20_33_refresh_closes_an_open_question_and_keeps_a_tick_on_a_row_still_clearable", async () => {
  const s = setup(list());
  await settle();
  s.card.press({ does: "tick", key: "gateway_runtime", on: true });
  s.card.press({ does: "clear" });
  assert.notEqual(s.last()?.question, null);
  s.card.press({ does: "refresh" });
  assert.equal(s.last()?.question, null);
  s.card.press({ does: "yes" });
  await settle();
  assert.equal(s.asked.filter((one) => one.startsWith("clear")).length, 0, "a yes after Refresh sends nothing");
  assert.equal(s.last()?.rows.find((one) => one.key === "gateway_runtime")?.ticked, true);
  assert.equal(s.last()?.canClear, true);
});

test("s20_33_s19_37_contents_asked_before_a_refresh_are_not_used", async () => {
  const s = setup(list());
  await settle();
  s.control.hold = "entries";
  s.card.press({ does: "contents", key: "hf_hub" });
  s.control.hold = null;
  s.card.press({ does: "refresh" });
  await settle();
  s.control.held.shift()?.({ entries: [{ name: "late", path: "C:\\late", size_bytes: 1 }], truncated: false });
  await settle();
  const hub = s.last()?.rows.find((one) => one.key === "hf_hub");
  assert.equal(hub?.contents, null);
  assert.equal(hub?.contentsButton, "Contents");
});

test("s20_33_a_closed_card_uses_no_late_answer", async () => {
  const s = setup(list());
  s.control.hold = "list";
  await settle();
  s.card.press({ does: "refresh" });
  const shown = s.views.length;
  s.card.stop();
  s.control.held.shift()?.(list({ total_bytes: 1 }));
  await settle();
  assert.equal(s.views.length, shown);
  s.card.press({ does: "refresh" });
  assert.equal(s.asked.filter((one) => one === "refresh").length, 1);

  // Closed while a Clear is out: its answer is not used and nothing is asked after it.
  const c = setup(list());
  await settle();
  c.card.press({ does: "tick", key: "gateway_runtime", on: true });
  c.card.press({ does: "clear" });
  c.control.hold = "clear";
  c.card.press({ does: "yes" });
  const before = c.views.length;
  c.card.stop();
  c.control.held.shift()?.("unknown");
  await settle();
  assert.equal(c.views.length, before);
  assert.deepEqual(c.asked, ["list", `clear ${JSON.stringify({ keys: ["gateway_runtime"] })}`]);
});
