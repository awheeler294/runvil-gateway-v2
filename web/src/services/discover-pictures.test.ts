// Which publishers' pictures failed to load (S-20.29): remembered while the page is open.
import assert from "node:assert/strict";
import { test } from "node:test";

import { failedPictures, markPictureFailed, resetPictures } from "./discover-pictures.ts";

test("s20_29_a_failed_picture_is_remembered_for_that_publisher_only_until_reset", () => {
  resetPictures();
  assert.equal(failedPictures().has("acme"), false);
  markPictureFailed("acme");
  assert.equal(failedPictures().has("acme"), true);
  assert.equal(failedPictures().has("other"), false);
  markPictureFailed("acme");
  assert.equal(failedPictures().size, 1);
  resetPictures();
  assert.equal(failedPictures().has("acme"), false);
});
