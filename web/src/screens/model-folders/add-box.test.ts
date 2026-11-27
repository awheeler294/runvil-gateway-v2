// "Type a folder path" with Add (add-box.ts; S-20.41, S-20.4): Workshop's
// frame is sandboxed without `allow-forms` (web/WORKSHOP-PANEL.md), so a
// form's submit never fires there; the box is no form, and Add and Enter
// work by their own listeners. The typed path is cleared once staged and
// kept after a refusal. In jsdom, a test-only document for Node
// (OVERNIGHT-DECISIONS.md entry 66).

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { ADD_PLACEHOLDER, addBox } from "./add-box.ts";

/** Lets the answer's promise settle. */
const settled = (): Promise<void> => new Promise((done) => setTimeout(done, 0));

function opened() {
  const dom = new JSDOM("<!doctype html><html><body></body></html>");
  const document = dom.window.document;
  const added: string[] = [];
  let answer = true;
  const made = addBox(document as unknown as Document, (typed) => {
    added.push(typed);
    return Promise.resolve(answer);
  });
  document.body.append(made.box as unknown as Node);
  const input = made.box.querySelector("input");
  const button = made.box.querySelector("button");
  assert.ok(input !== null && button !== null);
  const key = (name: string): void => {
    input.dispatchEvent(new dom.window.KeyboardEvent("keydown", { key: name, bubbles: true, cancelable: true }) as unknown as Event);
  };
  return { dom, made, input, button, added, key, answer: (next: boolean) => void (answer = next) };
}

test("s20_41_s20_4_adding_needs_no_form_so_it_works_in_workshops_frame", async () => {
  const { dom, made, input, button, added, key, answer } = opened();
  assert.equal(dom.window.document.querySelector("form"), null, "a form never submits in Workshop's sandboxed frame");
  assert.equal(button.type, "button");
  assert.equal(button.textContent, "Add");
  assert.equal(input.placeholder, ADD_PLACEHOLDER);
  assert.equal(ADD_PLACEHOLDER, "Type a folder path");

  input.value = "F:\\New";
  button.click();
  await settled();
  assert.deepEqual(added, ["F:\\New"]);
  assert.equal(input.value, "", "cleared once staged");

  answer(false);
  input.value = "K:\\nowhere";
  key("Enter");
  await settled();
  assert.deepEqual(added, ["F:\\New", "K:\\nowhere"]);
  assert.equal(input.value, "K:\\nowhere", "kept after a refusal");

  key("a");
  await settled();
  assert.equal(added.length, 2, "only Enter adds");

  made.busy(true);
  assert.equal(button.disabled, true);
  made.busy(false);
  assert.equal(button.disabled, false);
});

test("s20_41_the_box_is_not_cleared_when_more_was_typed_meanwhile", async () => {
  const { input, button } = opened();
  input.value = "F:\\New";
  button.click();
  input.value = "F:\\Newer";
  await settled();
  assert.equal(input.value, "F:\\Newer");
});
