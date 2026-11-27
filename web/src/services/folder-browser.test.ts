// The folder window's calls (folder-browser.ts; S-20.41, S-19.21 to
// S-19.23, S-20.6, decision 528): the address asked, the answer read
// field by field, a subfolder's path, and every failure given back as
// words for the window to show inside it. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Answer, type Browsed, FOLDERS, folderAddress, folderBrowser, insideOf, readListing } from "./folder-browser.ts";

const json = "application/json";

test("s20_41_s19_21_the_address_asks_the_folder_and_hidden_ones_only_when_on", () => {
  assert.equal(FOLDERS, "/admin/folders");
  assert.equal(folderAddress("", false), "/admin/folders?path=");
  assert.equal(folderAddress("C:\\Users\\me\\My models & more", false), "/admin/folders?path=C%3A%5CUsers%5Cme%5CMy%20models%20%26%20more");
  assert.equal(folderAddress("/home/me", true), "/admin/folders?path=%2Fhome%2Fme&show_hidden=1");
});

test("s20_41_s19_23_the_answer_is_read_field_by_field", () => {
  assert.deepEqual(
    readListing({
      current: "C:\\Users\\me",
      parent: "C:\\Users",
      entries: [{ name: "Models", has_models: true, hidden: false }, { name: ".cache", has_models: false, hidden: true }, { name: "" }, { hidden: true }, "x"],
      suggestions: ["C:\\Users\\me", "", 3, "D:\\"],
      truncated: false,
      model_files_here: [],
    }),
    {
      current: "C:\\Users\\me",
      parent: "C:\\Users",
      entries: [{ name: "Models", hidden: false }, { name: ".cache", hidden: true }],
      suggestions: ["C:\\Users\\me", "D:\\"],
    },
  );
  assert.deepEqual(readListing({ current: "C:\\", parent: null }), { current: "C:\\", parent: null, entries: [], suggestions: [] });
  assert.deepEqual(readListing({ current: "C:\\", parent: "" })?.parent, null);
  for (const bad of [undefined, null, [], {}, { current: "" }, { current: 3 }]) {
    assert.equal(readListing(bad), undefined, JSON.stringify(bad));
  }
});

test("s20_41_a_subfolders_path_uses_the_folders_own_separator", () => {
  assert.equal(insideOf("C:\\Users\\me", "Models"), "C:\\Users\\me\\Models");
  assert.equal(insideOf("C:\\", "Users"), "C:\\Users");
  assert.equal(insideOf("/home/me", "models"), "/home/me/models");
  assert.equal(insideOf("/", "home"), "/home");
});

/** A folder browser on answers given in turn, with what was asked and read. */
function answering(...answers: (Answer | undefined)[]) {
  const asked: string[] = [];
  const browse = folderBrowser({
    send(method, path) {
      asked.push(`${method} ${path}`);
      return Promise.resolve(answers.shift());
    },
    readHere(answer) {
      if (answer.status === 200) {
        return { json: JSON.parse(answer.body) as unknown };
      }
      return { words: `words for ${answer.status}` };
    },
  });
  return { asked, browse };
}

test("s20_41_s20_6_every_failure_comes_back_as_words_for_the_window", async () => {
  const { asked, browse } = answering(
    { status: 200, body: '{"current":"C:\\\\Users\\\\me","parent":null,"entries":[],"suggestions":[]}', contentType: json },
    { status: 403, body: "", contentType: json },
    { status: 200, body: '{"nothing":true}', contentType: json },
    undefined,
  );
  const listed: Browsed = await browse("", false);
  assert.deepEqual(listed, { kind: "listed", listing: { current: "C:\\Users\\me", parent: null, entries: [], suggestions: [] } });
  assert.deepEqual(await browse("D:\\Private", true), { kind: "failed", words: "words for 403" });
  assert.deepEqual(await browse("D:\\", false), { kind: "failed", words: "The Gateway sent an answer this page can't read (200)." });
  assert.deepEqual(await browse("E:\\", false), { kind: "none" }, "a call the page may not make shows nothing");
  assert.deepEqual(asked, [
    "GET /admin/folders?path=",
    "GET /admin/folders?path=D%3A%5CPrivate&show_hidden=1",
    "GET /admin/folders?path=D%3A%5C",
    "GET /admin/folders?path=E%3A%5C",
  ]);
});
