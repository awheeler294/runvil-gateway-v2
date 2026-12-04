// The Gateway section's words (words.ts, S-20.28's words word for word). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { QUESTION, STOPPED } from "./words.ts";

test("s20_28_the_question_and_the_stopped_words_are_the_specs", () => {
  assert.equal(QUESTION, "Stop the Gateway? Programs using it lose their models until it is started again.");
  assert.equal(STOPPED, "The Gateway has stopped. Start it again, then open Settings from its tray icon.");
});
