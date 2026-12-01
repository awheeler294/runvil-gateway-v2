// `loose` (services/fields.ts): a reply's fields by their documented names.

import assert from "node:assert/strict";
import { test } from "node:test";
import { loose } from "./fields.ts";

test("loose reads an object's fields and anything else as having none", () => {
  assert.deepEqual(loose<{ models: number }>({ models: [1] }).models, [1]);
  assert.equal(loose<{ models: number }>([{ models: 1 }]).models, undefined);
  assert.equal(loose<{ models: number }>(null).models, undefined);
  assert.equal(loose<{ models: number }>("text").models, undefined);
});
