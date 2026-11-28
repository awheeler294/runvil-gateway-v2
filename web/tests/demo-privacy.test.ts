// The demo for showing the page (milestone 17.9, sketches/gateway-demo.html)
// holds nothing real or private: not this computer's user name or its
// folders, not the owner's name, no address at the owner's organisation,
// and nothing shaped like a real key. Run by `npm run test:unit` (and so by
// the pre-push hook) on the demo as it is committed; rebuild it with
// `node sketches/demo/build.ts` from the top folder.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

const DEMO = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "sketches", "gateway-demo.html");

/** Words that must never appear, in any case. */
const NAMES: readonly string[] = ["cleanroom", "users\\cleanroom", "users\\\\cleanroom", "prevatte", "cynthia", "@cppalliance"];

/** Strings shaped like real keys and tokens. */
const KEY_SHAPES: readonly RegExp[] = [
  /\bsk-[A-Za-z0-9_-]{16,}/,
  /\bhf_[A-Za-z0-9]{20,}/,
  /\bgh[pousr]_[A-Za-z0-9]{30,}/,
  /\bgithub_pat_[A-Za-z0-9_]{20,}/,
  /\bAIza[0-9A-Za-z_-]{30,}/,
  /\bAKIA[0-9A-Z]{16}\b/,
  /\bxox[abprs]-[A-Za-z0-9-]{10,}/,
  /\bgsk_[A-Za-z0-9]{20,}/,
  /\brgw[A-Za-z0-9_-]{16,}/,
  /Bearer\s+[A-Za-z0-9._~+/-]{20,}/,
];

/** The user folders named in `text` (`Users\<name>`, `Users/<name>`). */
function userFolders(text: string): Set<string> {
  return new Set([...text.matchAll(/Users[\\/]+([A-Za-z0-9._-]+)/g)].map((found) => found[1] ?? ""));
}

/** What in `text` is private or key-shaped; empty when nothing is. */
function problems(text: string): string[] {
  const lower = text.toLowerCase();
  const found = NAMES.filter((name) => lower.includes(name)).map((name) => `the word ${JSON.stringify(name)}`);
  for (const shape of KEY_SHAPES) {
    const match = shape.exec(text);
    if (match !== null) {
      found.push(`a key-shaped string (${shape.source})`);
    }
  }
  for (const folder of userFolders(text)) {
    if (folder !== "demo") {
      found.push(`a user folder other than C:\\Users\\demo (${folder.length} letters)`);
    }
  }
  return found;
}

test("demo_17_9_the_privacy_check_catches_each_kind_of_problem", () => {
  assert.deepEqual(problems("C:\\Users\\demo\\Models demo-key-1234 sk-…6789"), []);
  assert.equal(problems("C:\\Users\\CleanRoom\\x").length > 0, true);
  assert.equal(problems("C:\\Users\\someone\\x").length, 1);
  assert.equal(problems(`token ${"hf_"}${"a".repeat(30)}`).length, 1);
  assert.equal(problems(`key ${"sk-"}${"b".repeat(30)}`).length, 1);
  assert.equal(problems("mail someone@cppalliance.org").length, 1);
});

test("demo_17_9_the_demo_holds_nothing_real_or_private", () => {
  const text = readFileSync(DEMO, "utf8");
  assert.ok(text.includes("Demo with made-up data — no Gateway is running"), "the demo file is the built demo");
  assert.deepEqual(problems(text), []);
});
