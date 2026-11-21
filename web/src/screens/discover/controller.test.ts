// The Discover screen's state (controller.ts, S-20.15 to S-20.18): it
// searches at once when opened and 0.3 s after the last key press, only the
// newest search is shown, a pasted repo is opened, a failed search shows its
// message; "Fits my machine" asks the model pages six at a time; a selection
// asks its versions once and again when its download ends, and its model
// card once; nothing is asked after the screen closes. Node's own test
// runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type DiscoverView, type Sources, openDiscover } from "./controller.ts";

const GB = 1e9;

/** A store a test sets by hand. */
function fakeStore<T>(value: T) {
  const watchers = new Set<(now: T) => void>();
  return {
    now: () => value,
    watch(watcher: (now: T) => void) {
      watchers.add(watcher);
      watcher(value);
      return () => {
        watchers.delete(watcher);
      };
    },
    set(next: T) {
      value = next;
      for (const watcher of watchers) {
        watcher(value);
      }
    },
    watched: () => watchers.size,
  };
}

/** A call whose answer the test gives later. */
interface Held {
  readonly what: string;
  /** The call's abort signal, when it has one. */
  readonly signal: AbortSignal | undefined;
  answer(value: unknown): Promise<void>;
}

function fakeSources() {
  const held: Held[] = [];
  const timers: (() => void)[] = [];
  const hold = (what: string, signal?: AbortSignal) =>
    new Promise<unknown>((done) => {
      held.push({
        what,
        signal,
        async answer(value) {
          done(value);
          await new Promise((settle) => setTimeout(settle, 0));
        },
      });
    });
  const library = fakeStore({ known: true, rows: [{ repo: "Qwen/Qwen3-4B-GGUF:Q4_K_M", downloaded: true }] as { repo: string | null; downloaded: boolean }[] });
  const memory = fakeStore({ card: { free: 8 * GB, total: 9 * GB } as { free: number | null; total: number | null } | null, ramFree: 12 * GB as number | undefined });
  const diskFree = fakeStore<number | undefined>(100 * GB);
  const downloads = fakeStore({ known: true, rows: [] as never[], starting: [] as string[], cancelling: [] as number[] });
  const started: string[] = [];
  const sources: Sources = {
    library,
    memory,
    diskFree,
    downloads,
    start: (source) => {
      started.push(source);
    },
    cancel: () => undefined,
    search: (path, signal) => hold(`search ${path}`, signal) as ReturnType<Sources["search"]>,
    model: (owner, name, signal) => hold(`model ${owner}/${name}`, signal),
    versions: (owner, name) => hold(`versions ${owner}/${name}`),
    readme: (owner, name) => hold(`readme ${owner}/${name}`) as Promise<string | null>,
    later(run) {
      timers.push(run);
      return () => {
        const index = timers.indexOf(run);
        if (index >= 0) {
          timers.splice(index, 1);
        }
      };
    },
  };
  return { sources, held, timers, library, memory, downloads, started };
}

const result = (id: string, more: Record<string, unknown> = {}) => ({ id, likes: 1, downloads: 2, lastModified: "2026-01-02T00:00:00Z", ...more });

/** Answers the first held call whose description starts with `what`. */
async function answer(held: Held[], what: string, value: unknown): Promise<void> {
  const index = held.findIndex((one) => one.what.startsWith(what));
  assert.ok(index >= 0, `no held call ${what}: ${held.map((one) => one.what).join(", ")}`);
  const [call] = held.splice(index, 1);
  await call?.answer(value);
}

test("s20_15_opening_searches_at_once_and_typing_searches_after_0_3_s_showing_only_the_newest", async () => {
  const fake = fakeSources();
  let view: DiscoverView | undefined;
  const screen = openDiscover(fake.sources, (now) => {
    view = now;
  });
  assert.equal(view?.head, "Searching Hugging Face…");
  assert.equal(fake.held.length, 1, "opening searches with an empty box");
  screen.type("qwen");
  screen.type("qwen3");
  assert.equal(fake.timers.length, 1, "one wait after the last key");
  fake.timers.shift()?.();
  assert.equal(fake.held.length, 2);
  await answer(fake.held, "search /admin/hf/search?q=qwen3", { ok: true, value: [result("Qwen/Qwen3-4B-GGUF"), result("a/b")] });
  await answer(fake.held, "search /admin/hf/search?filter", { ok: true, value: [result("old/one")] });
  assert.equal(view?.head, "2 results", "the older search's late answer is not shown");
  assert.deepEqual(
    view?.list.kind === "rows" ? view.list.rows.map((row) => [row.name, row.downloaded, row.selected]) : [],
    [
      ["Qwen3-4B-GGUF", true, true],
      ["b", false, false],
    ],
  );
  assert.equal(view?.details?.versions.kind, "loading");
  assert.ok(fake.held.some((one) => one.what === "versions Qwen/Qwen3-4B-GGUF"));
  screen.stop();
});

test("s20_15_chips_search_once_per_tag_and_a_failed_search_shows_its_message", async () => {
  const fake = fakeSources();
  let view: DiscoverView | undefined;
  const screen = openDiscover(fake.sources, (now) => {
    view = now;
  });
  await answer(fake.held, "search", { ok: true, value: [] });
  assert.deepEqual(view?.list, { kind: "note", text: "No GGUF models match that search." });
  screen.chip("Embedding");
  assert.deepEqual(view?.chips, ["Embedding"]);
  assert.equal(fake.held.length, 0, "a click waits briefly");
  fake.timers.shift()?.();
  assert.equal(fake.held.length, 2, "two tags, two searches");
  await answer(fake.held, "search", { ok: true, value: [result("a/b")] });
  await answer(fake.held, "search", { ok: false, message: "Hugging Face answered 429: slow down" });
  assert.deepEqual(view?.list, { kind: "note", text: "Hugging Face answered 429: slow down" });
  screen.sort("lastModified");
  fake.timers.shift()?.();
  assert.ok(fake.held.length > 0 && fake.held.every((one) => one.what.includes("sort=lastModified")));
  screen.stop();
});

test("s20_15_a_pasted_repo_is_opened_and_a_refusal_matches_nothing", async () => {
  const fake = fakeSources();
  let view: DiscoverView | undefined;
  const screen = openDiscover(fake.sources, (now) => {
    view = now;
  });
  screen.type("https://huggingface.co/a/b");
  fake.timers.shift()?.();
  await answer(fake.held, "model a/b", { id: "a/b", tags: ["gguf", 3, "chat"], downloads: 5 });
  await answer(fake.held, "search", { ok: true, value: [result("x/y")] });
  assert.equal(view?.head, "1 result");
  assert.deepEqual(view?.details?.tags, ["gguf", "chat"]);
  screen.type("c/d");
  fake.timers.shift()?.();
  await answer(fake.held, "model c/d", undefined);
  assert.deepEqual(view?.list, { kind: "note", text: "No GGUF models match that search." });
  screen.stop();
});

test("s20_17_fits_my_machine_asks_the_model_pages_six_at_a_time_and_hides_too_large_results", async () => {
  const fake = fakeSources();
  let view: DiscoverView | undefined;
  const screen = openDiscover(fake.sources, (now) => {
    view = now;
  });
  const ids = ["o/Big-70B", "o/Small-1B", ...Array.from({ length: 6 }, (_, i) => `o/m${i}`)];
  await answer(fake.held, "search", { ok: true, value: ids.map((id) => result(id)) });
  // The selected repo's page, already read, is not asked again.
  await answer(fake.held, "model o/Big-70B", { siblings: [{ rfilename: "x-Q2_K.gguf", size: 5 * GB }] });
  screen.fits();
  const pages = () => fake.held.filter((one) => one.what.startsWith("model "));
  assert.equal(pages().length, 6, "six at a time");
  assert.equal(view?.head, "Checking sizes… 8 of 8 so far");
  await answer(fake.held, "model o/Small-1B", { siblings: [{ rfilename: "x-Q8_0.gguf", size: 20 * GB }] });
  assert.equal(pages().length, 6, "the next ones start as others end");
  for (let i = 0; i < 6; i += 1) {
    await answer(fake.held, "model o/m", undefined);
  }
  assert.equal(view?.head, "7 of 8 fit this machine");
  assert.deepEqual(
    view?.list.kind === "rows" ? view.list.rows.map((row) => row.name) : [],
    ["Big-70B", "m0", "m1", "m2", "m3", "m4", "m5"],
  );
  screen.stop();
});

test("s20_16_s20_18_a_selection_asks_its_versions_once_and_again_when_its_download_ends", async () => {
  const fake = fakeSources();
  let view: DiscoverView | undefined;
  const screen = openDiscover(fake.sources, (now) => {
    view = now;
  });
  await answer(fake.held, "search", { ok: true, value: [result("a/b"), result("c/d")] });
  await answer(fake.held, "versions a/b", { versions: [{ file: "b-Q4_K_M.gguf", quant: "Q4_K_M", size_bytes: GB, download_bytes: GB, downloaded: false }] });
  await answer(fake.held, "model a/b", { id: "a/b", tags: [] });
  const table = view?.details?.versions;
  assert.equal(table?.kind, "table");
  screen.download("a/b:Q4_K_M");
  assert.deepEqual(fake.started, ["a/b:Q4_K_M"]);
  const running = { id: 1, source: "a/b:Q4_K_M", status: "running", error: null, fraction: 0.5, model: null, startedBy: "download" };
  fake.downloads.set({ known: true, rows: [running] as never[], starting: [], cancelling: [] });
  assert.equal(view?.details?.versions.kind === "table" ? view.details.versions.rows[0]?.action.kind : "", "progress");
  assert.equal(fake.held.filter((one) => one.what === "versions a/b").length, 0);
  fake.downloads.set({ known: true, rows: [{ ...running, status: "done" }] as never[], starting: [], cancelling: [] });
  assert.equal(fake.held.filter((one) => one.what === "versions a/b").length, 1, "asked again once its download ended");
  assert.equal(view?.details?.versions.kind, "table", "the table stays while asked again");
  screen.choose("c/d");
  assert.ok(fake.held.some((one) => one.what === "versions c/d"));
  await answer(fake.held, "versions c/d", undefined);
  assert.equal(view?.details?.versions.kind, "failed");
  screen.stop();
  assert.equal(fake.downloads.watched() + fake.library.watched() + fake.memory.watched(), 0, "every watch stops on close");
  const asked = fake.held.length;
  screen.type("x");
  assert.equal(fake.timers.length + fake.held.length, asked, "nothing is asked after closing");
});

test("s20_17_a_new_search_or_turning_the_filter_off_stops_the_size_checks_at_once", async () => {
  const fake = fakeSources();
  const screen = openDiscover(fake.sources, () => undefined);
  await answer(fake.held, "search", { ok: true, value: Array.from({ length: 10 }, (_, i) => result(`o/m${i}`)) });
  screen.fits();
  const checks = () => fake.held.filter((one) => one.what.startsWith("model ") && one.signal !== undefined);
  assert.equal(checks().length, 6);
  screen.type("new");
  fake.timers.shift()?.();
  assert.ok(checks().every((one) => one.signal?.aborted === true), "the checks in flight are stopped at once");
  for (const check of checks()) {
    fake.held.splice(fake.held.indexOf(check), 1);
    await check.answer(undefined);
  }
  assert.deepEqual(checks().map((one) => `${one.what} ${one.signal?.aborted}`), [], "the old queue is dropped");
  await answer(fake.held, "search /admin/hf/search?q=new", { ok: true, value: [result("n/one"), result("n/two")] });
  assert.deepEqual(
    checks().map((one) => one.what),
    ["model n/one", "model n/two"],
    "the new results are checked",
  );
  screen.fits();
  assert.ok(checks().every((one) => one.signal?.aborted === true), "turning it off stops them too");
  screen.stop();
});

test("s20_15_rapid_chip_and_sort_clicks_make_one_search_and_stop_the_one_before", async () => {
  const fake = fakeSources();
  const screen = openDiscover(fake.sources, () => undefined);
  const first = fake.held[0];
  screen.chip("Chat");
  screen.chip("STT");
  screen.sort("trendingScore");
  assert.equal(fake.timers.length, 1, "one wait for the last click");
  assert.equal(first?.signal?.aborted, false);
  fake.timers.shift()?.();
  assert.equal(first?.signal?.aborted, true, "the search before is stopped");
  const searches = fake.held.filter((one) => one.what.startsWith("search ") && one.signal?.aborted === false);
  assert.deepEqual(
    searches.map((one) => one.what.slice(one.what.indexOf("pipeline_tag="))),
    ["pipeline_tag=text-generation", "pipeline_tag=automatic-speech-recognition"],
  );
  assert.ok(searches.every((one) => one.what.includes("sort=trendingScore")));
  screen.stop();
});

test("s20_16_a_selection_asks_its_model_card_once_and_shows_it_when_it_comes", async () => {
  const fake = fakeSources();
  let view: DiscoverView | undefined;
  const screen = openDiscover(fake.sources, (now) => {
    view = now;
  });
  await answer(fake.held, "search", { ok: true, value: [result("a/b"), result("c/d")] });
  assert.equal(view?.details?.card, null, "nothing while it is asked");
  await answer(fake.held, "readme a/b", "# Card");
  assert.equal(view?.details?.card, "# Card");
  screen.choose("c/d");
  await answer(fake.held, "readme c/d", null);
  assert.equal(view?.details?.card, null, "none to show: left out");
  screen.choose("a/b");
  assert.equal(view?.details?.card, "# Card");
  assert.equal(fake.held.filter((one) => one.what.startsWith("readme")).length, 0, "each card is asked once");
  screen.stop();
});
