// The Model folders screen's controller (controller.ts; S-20.41, S-20.21,
// S-20.6, decisions 526 and 530) on fake stores: each change staged as an
// edit of `local.scan_dirs`; the typed path cleared once staged and kept
// after a refusal or a 412; a refusal shown with each of its problems; one
// change at a time; the suggestions asked once; every watch stopped when
// the screen closes. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Edit, type FoldersView, type ScanFolders, type SettingsOutcome, STALE_WORDS, openModelFolders } from "./controller.ts";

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

const SAVED: ScanFolders = {
  known: true,
  entries: ["D:\\Models"],
  folders: [{ path: "D:\\Models", subfolders: false, source: "file", status: "ok", models: 2 }],
};

/** Opens the screen; `suggested` is `null` when the suggestions give no answer to use. */
function opened(suggested: readonly string[] | null = ["C:\\Users\\me\\.lmstudio\\models"]) {
  const folders = fakeStore<ScanFolders>(SAVED);
  const staged = fakeStore<readonly unknown[] | null>(null);
  const shown: FoldersView[] = [];
  const edits: Edit[] = [];
  const notices: string[] = [];
  let asked = 0;
  let answer: SettingsOutcome = { kind: "staged" };
  let release: (() => void) | undefined;
  let hold = false;
  const screen = openModelFolders(
    {
      folders: folders.store,
      staged: staged.store,
      suggested() {
        asked += 1;
        return Promise.resolve(suggested ?? undefined);
      },
      async stage(edit) {
        edits.push(edit);
        if (hold) {
          await new Promise<void>((done) => (release = done));
        }
        return answer;
      },
      notify: (text) => void notices.push(text),
    },
    (view) => shown.push(view),
  );
  const last = (): FoldersView => {
    const view = shown.at(-1);
    assert.ok(view !== undefined);
    return view;
  };
  return {
    folders,
    staged,
    screen,
    last,
    edits,
    notices,
    asked: () => asked,
    answer: (next: SettingsOutcome) => void (answer = next),
    hold: () => void (hold = true),
    release: () => release?.(),
  };
}

test("s20_41_the_screen_shows_the_folders_and_asks_the_suggestions_once", async () => {
  const { last, folders, staged, asked } = opened();
  await Promise.resolve();
  assert.equal(asked(), 1);
  assert.deepEqual(last().chips, ["C:\\Users\\me\\.lmstudio\\models"]);
  assert.deepEqual(
    last().rows.map((row) => row.path),
    ["D:\\Models"],
  );
  staged.set(["D:\\Models", "F:\\New"]);
  assert.deepEqual(
    last().rows.map((row) => [row.path, row.count]),
    [
      ["D:\\Models", "2 models"],
      ["F:\\New", "—"],
    ],
  );
  folders.set({ ...SAVED, folders: [{ ...SAVED.folders[0]!, status: "missing" }] });
  assert.equal(last().rows[0]?.status?.label, "Missing");
  assert.equal(asked(), 1, "the suggestions are asked only when the screen opens");
});

test("s20_41_failed_suggestions_say_no_suggestions", async () => {
  const { last } = opened(null);
  await Promise.resolve();
  await Promise.resolve();
  assert.equal(last().noSuggestions, true);
});

test("s20_41_add_by_typing_stages_and_clears_the_box", async () => {
  const { screen, edits } = opened();
  assert.equal(await screen.addTyped("  F:\\New "), true);
  assert.deepEqual(edits, [{ kind: "add", path: "  F:\\New " }]);
  assert.equal(await screen.addChip("C:\\Users\\me\\.lmstudio\\models"), true);
  assert.deepEqual(edits[1], { kind: "add", path: "C:\\Users\\me\\.lmstudio\\models" });
});

test("s20_41_a_folder_already_listed_or_nothing_typed_clears_the_box_and_stages_nothing", async () => {
  const { screen, edits, answer } = opened();
  assert.equal(await screen.addTyped("   "), false, "nothing typed: nothing happens");
  assert.equal(edits.length, 0);
  answer({ kind: "unchanged" });
  assert.equal(await screen.addTyped("d:\\models"), true);
});

test("s20_41_s20_6_a_refusal_keeps_the_typed_path_and_shows_each_problem", async () => {
  const { screen, notices, answer } = opened();
  answer({
    kind: "refused",
    refusal: {
      status: 422,
      code: "config_write_rejected",
      message: "The configuration has 1 problem.",
      problems: [
        { pointer: "/config/local/scan_dirs/1", message: "local.scan_dirs (F:\\New): Path does not exist" },
        { pointer: "", message: "" },
      ],
    },
  });
  assert.equal(await screen.addTyped("F:\\New"), false);
  assert.deepEqual(notices, ["The configuration has 1 problem.", "local.scan_dirs (F:\\New): Path does not exist"]);
});

test("s20_21_stale_revision_reads_again_and_says_so", async () => {
  const { screen, notices, answer } = opened();
  answer({ kind: "stale", message: STALE_WORDS });
  assert.equal(await screen.addTyped("F:\\New"), false, "what was typed stays");
  assert.deepEqual(notices, ["The settings changed since you opened this. Check your change and save again."]);
  answer({ kind: "failed" });
  assert.equal(await screen.addTyped("F:\\New"), false);
  assert.equal(notices.length, 1, "a failure's reason is already shown");
});

test("s20_41_remove_and_include_subfolders_stage_the_list", async () => {
  const { screen, edits } = opened();
  await screen.subfolders(0, "D:\\Models", true);
  await screen.remove(0, "D:\\Models");
  assert.deepEqual(edits, [
    { kind: "subfolders", index: 0, path: "D:\\Models", on: true },
    { kind: "remove", index: 0, path: "D:\\Models" },
  ]);
});

test("s20_41_one_change_at_a_time", async () => {
  const { screen, edits, last, hold, release } = opened();
  hold();
  const first = screen.remove(0, "D:\\Models");
  assert.equal(last().busy, true);
  assert.equal(await screen.addTyped("F:\\New"), false, "refused while another change waits");
  await screen.subfolders(0, "D:\\Models", true);
  assert.equal(edits.length, 1);
  release();
  await first;
  assert.equal(last().busy, false);
});

test("s20_41_closing_stops_every_watch", () => {
  const { screen, folders, staged } = opened();
  assert.equal(folders.watchers(), 1);
  assert.equal(staged.watchers(), 1);
  screen.stop();
  assert.equal(folders.watchers(), 0);
  assert.equal(staged.watchers(), 0);
});
