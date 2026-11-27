// The folder window's logic (folder-window.ts; S-20.41, S-19.21 to S-19.23,
// S-20.6, decisions 527 and 528) on a fake folder route: it opens at the
// home folder; "← Up" goes to the parent, and at the top shows "This PC"
// with the answer's suggestions (where "Use this folder" is greyed); a
// subfolder goes in; "Show hidden folders" asks again; a refusal or any
// other failure shows its words inside the win, which stays where it
// was; only the newest answer counts; "Use this folder" stages the folder
// and closes once answered; Cancel closes. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Browsed, type Listing, NO_FOLDERS, THIS_PC, type WindowView, openFolderWindow } from "./folder-window.ts";

/** Lets the answers' promises settle. */
const settled = (): Promise<void> => new Promise((done) => setTimeout(done, 0));

const HOME: Listing = {
  current: "C:\\Users\\me",
  parent: "C:\\Users",
  entries: [{ name: "Models", hidden: false }, { name: "Documents", hidden: false }],
  suggestions: ["C:\\Users\\me", "C:\\", "D:\\"],
};
const USERS: Listing = { current: "C:\\Users", parent: "C:\\", entries: [{ name: "me", hidden: false }], suggestions: HOME.suggestions };
const ROOT: Listing = { current: "C:\\", parent: null, entries: [{ name: "Users", hidden: false }], suggestions: HOME.suggestions };
const D: Listing = { current: "D:\\", parent: null, entries: [], suggestions: HOME.suggestions };

/** The folders the fake route knows, by path and whether hidden ones are listed. */
function tree(path: string, hidden: boolean): Browsed {
  if (path === "" || path === "C:\\Users\\me") {
    return { kind: "listed", listing: hidden ? { ...HOME, entries: [...HOME.entries, { name: ".cache", hidden: true }] } : HOME };
  }
  if (path === "C:\\Users\\me\\Models") {
    return { kind: "listed", listing: { ...HOME, current: path, parent: "C:\\Users\\me", entries: [] } };
  }
  const known: Record<string, Listing> = { "C:\\Users": USERS, "C:\\": ROOT, "D:\\": D };
  const listing = known[path];
  if (listing !== undefined) {
    return { kind: "listed", listing };
  }
  return { kind: "failed", words: "Credential or configuration directories are not browseable." };
}

/** Opens the win on the fake route; `answer` may change what the route gives. */
function opened(answer: (path: string, hidden: boolean) => Browsed | Promise<Browsed> = tree) {
  const asked: string[] = [];
  const staged: string[] = [];
  const shown: WindowView[] = [];
  let closed = 0;
  let release: (() => void) | undefined;
  let holdUse = false;
  const win = openFolderWindow(
    {
      browse(path, hidden) {
        asked.push(`${path}|${hidden ? "hidden" : ""}`);
        return Promise.resolve(answer(path, hidden));
      },
      async stage(path) {
        staged.push(path);
        if (holdUse) {
          await new Promise<void>((done) => (release = done));
        }
      },
      closed: () => void (closed += 1),
    },
    (view) => shown.push(view),
  );
  const last = (): WindowView => {
    const view = shown.at(-1);
    assert.ok(view !== undefined);
    return view;
  };
  return {
    win,
    asked,
    staged,
    last,
    closed: () => closed,
    holdUse: () => void (holdUse = true),
    release: () => release?.(),
  };
}

test("s20_41_window_opens_at_home", async () => {
  const { asked, last } = opened();
  assert.deepEqual(asked, ["|"], "the home folder: an empty path (S-19.21)");
  assert.equal(last().busy, true);
  assert.equal(last().canUse, false, "nothing to use before the first answer");
  await settled();
  assert.deepEqual(last(), {
    where: "C:\\Users\\me",
    up: true,
    folders: ["Models", "Documents"],
    empty: false,
    hidden: false,
    canUse: true,
    message: null,
    busy: false,
  });
});

test("s20_41_a_subfolder_goes_in_and_up_goes_to_the_parent", async () => {
  const { win, asked, last } = opened();
  await settled();
  win.open(0);
  await settled();
  assert.equal(last().where, "C:\\Users\\me\\Models");
  assert.deepEqual(last().folders, []);
  assert.equal(last().empty, true, `"${NO_FOLDERS}"`);
  win.up();
  await settled();
  assert.equal(last().where, "C:\\Users\\me");
  win.up();
  await settled();
  assert.equal(last().where, "C:\\Users");
  assert.deepEqual(asked, ["|", "C:\\Users\\me\\Models|", "C:\\Users\\me|", "C:\\Users|"]);
});

test("s20_41_up_at_the_top_shows_the_places", async () => {
  const { win, asked, last } = opened((path, hidden) => tree(path === "" ? "C:\\" : path, hidden));
  await settled();
  assert.equal(last().where, "C:\\");
  assert.equal(last().up, true, "← Up at the top leads to This PC");
  win.up();
  assert.deepEqual(last(), {
    where: THIS_PC,
    up: false,
    folders: ["C:\\Users\\me", "C:\\", "D:\\"],
    empty: false,
    hidden: false,
    canUse: false,
    message: null,
    busy: false,
  });
  assert.equal(THIS_PC, "This PC");
  assert.equal(asked.length, 1, "This PC is the answer's own suggestions: nothing asked");
  win.up();
  void win.choose();
  assert.equal(last().where, THIS_PC, "nothing above This PC, nothing to use there");
  win.open(2);
  await settled();
  assert.equal(last().where, "D:\\");
  assert.equal(last().canUse, true);
  assert.deepEqual(asked, ["|", "D:\\|"]);
});

test("s20_41_show_hidden_asks_again", async () => {
  const { win, asked, last } = opened();
  await settled();
  win.showHidden(true);
  assert.equal(last().hidden, true, "the box stays ticked while asking");
  await settled();
  assert.deepEqual(asked, ["|", "C:\\Users\\me|hidden"]);
  assert.deepEqual(last().folders, ["Models", "Documents", ".cache"]);
  assert.equal(last().hidden, true);
  win.open(0);
  await settled();
  assert.equal(asked.at(-1), "C:\\Users\\me\\Models|hidden", "kept for the next folders");
  win.showHidden(false);
  await settled();
  assert.equal(asked.at(-1), "C:\\Users\\me\\Models|");
});

test("s20_41_refusal_stays_in_place", async () => {
  const { win, asked, last } = opened((path, hidden) =>
    path === "C:\\Users\\me\\Documents" ? { kind: "failed", words: "System directories are not browseable." } : tree(path, hidden),
  );
  await settled();
  win.open(1);
  await settled();
  assert.equal(asked.at(-1), "C:\\Users\\me\\Documents|");
  assert.equal(last().where, "C:\\Users\\me", "stays on the folder shown before (decision 528)");
  assert.deepEqual(last().folders, ["Models", "Documents"]);
  assert.equal(last().message, "System directories are not browseable.");
  assert.equal(last().canUse, true);
  win.open(0);
  await settled();
  assert.equal(last().where, "C:\\Users\\me\\Models");
  assert.equal(last().message, null, "the next folder shown clears it");
});

test("s20_41_s20_6_a_failure_shows_in_the_window_and_stays_in_place", async () => {
  let unreachable = false;
  const { win, last } = opened((path, hidden) =>
    unreachable ? { kind: "failed", words: "Can't reach the Gateway. Is it running?" } : tree(path, hidden),
  );
  await settled();
  unreachable = true;
  win.showHidden(true);
  await settled();
  assert.equal(last().message, "Can't reach the Gateway. Is it running?");
  assert.equal(last().where, "C:\\Users\\me");
  assert.equal(last().hidden, false, "the box goes back: the folders shown are without hidden ones");
});

test("s20_41_a_failure_at_opening_shows_in_the_empty_window", async () => {
  const { last } = opened(() => ({ kind: "failed", words: "This page isn't signed in to the Gateway." }));
  await settled();
  assert.equal(last().message, "This page isn't signed in to the Gateway.");
  assert.equal(last().where, "");
  assert.equal(last().up, false);
  assert.equal(last().canUse, false);
});

test("s20_41_a_call_not_made_changes_nothing", async () => {
  const { last } = opened(() => ({ kind: "none" }));
  await settled();
  assert.equal(last().busy, false);
  assert.equal(last().message, null);
  assert.equal(last().where, "");
});

test("s20_41_only_the_newest_answer_counts", async () => {
  const held: ((browsed: Browsed) => void)[] = [];
  const { win, last } = opened((path, hidden) =>
    path === "C:\\Users" ? new Promise<Browsed>((done) => held.push(done)) : tree(path, hidden),
  );
  await settled();
  win.up();
  win.open(0);
  await settled();
  assert.equal(last().where, "C:\\Users\\me\\Models");
  held[0]?.({ kind: "listed", listing: USERS });
  await settled();
  assert.equal(last().where, "C:\\Users\\me\\Models", "an older answer is dropped");
  assert.equal(last().busy, false);
});

test("s20_41_use_this_folder_stages_it_and_closes_once_answered", async () => {
  const { win, staged, last, closed, holdUse, release } = opened();
  await settled();
  holdUse();
  const using = win.choose();
  assert.deepEqual(staged, ["C:\\Users\\me"]);
  assert.equal(last().canUse, false, "greyed while it waits");
  void win.choose();
  assert.equal(staged.length, 1, "once");
  assert.equal(closed(), 0);
  release();
  await using;
  assert.equal(closed(), 1, "closed whatever the answer (a refusal shows on the card)");
});

test("s20_41_use_is_greyed_while_a_folder_is_asked", async () => {
  const held: ((browsed: Browsed) => void)[] = [];
  const { win, staged, last } = opened((path, hidden) => (path === "C:\\Users" ? new Promise<Browsed>((done) => held.push(done)) : tree(path, hidden)));
  await settled();
  win.up();
  assert.equal(last().canUse, false);
  void win.choose();
  assert.deepEqual(staged, [], "never the folder being left");
});

test("s20_41_cancel_closes_and_drops_what_comes_after", async () => {
  const held: ((browsed: Browsed) => void)[] = [];
  const { win, staged, last, closed } = opened((path, hidden) => (path === "C:\\Users" ? new Promise<Browsed>((done) => held.push(done)) : tree(path, hidden)));
  await settled();
  win.up();
  const count = (): number => staged.length;
  win.cancel();
  assert.equal(closed(), 1);
  const before = last();
  held[0]?.({ kind: "listed", listing: USERS });
  await settled();
  assert.equal(last(), before, "nothing shown after closing");
  win.cancel();
  assert.equal(closed(), 1, "closed once");
  assert.equal(count(), 0);
});
