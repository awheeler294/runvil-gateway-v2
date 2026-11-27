// "Are you sure?" as drawn (draw-sure.ts; E-2.4; the approved sketch
// sketches/api-try-it.html; decisions 537 and 550; milestone 17.2): over
// the page, what will change and the exact request, as text; Cancel the
// default (it has the focus; Enter, Esc or a click outside cancel; Enter on
// Yes is Yes's own); red edge and button for x-destructive. In jsdom
// (OVERNIGHT-DECISIONS.md entry 66). Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { CANCEL_DEFAULT, sureDialog } from "./draw-sure.ts";

type Sure = Parameters<typeof sureDialog>[0];
type Press = Parameters<Parameters<typeof sureDialog>[1]>[0];

/** `sure` drawn in a fresh document; what was pressed. */
function drawn(sure: Sure) {
  const dom = new JSDOM("<!doctype html><html><body></body></html>");
  (globalThis as { document?: Document }).document = dom.window.document as unknown as Document;
  const pressed: Press[] = [];
  const part = sureDialog(sure, (press) => void pressed.push(press));
  dom.window.document.body.append(part as unknown as Node);
  return { part, pressed, window: dom.window };
}

test("e2_4_try_it_cancel_is_the_default", async () => {
  const sure = { words: "This stages <b>x</b>.", red: false, yes: "Yes, send it", request: "PATCH /admin/settings/server\nCookie: (this page's sign-in, not shown)" };
  const { part, pressed, window } = drawn(sure);
  const dialog = part.querySelector<HTMLElement>('[role="dialog"]');
  assert.ok(dialog !== null);
  assert.equal(dialog.getAttribute("aria-modal"), "true");
  assert.equal(dialog.querySelector("h3")?.textContent, "Are you sure?");
  assert.equal(dialog.querySelector(".rv-sure-what")?.textContent, "This stages <b>x</b>.");
  assert.equal(dialog.querySelector(".rv-sure-what b"), null);
  assert.ok(!dialog.querySelector(".rv-sure-what")?.classList.contains("rv-sure-danger"));
  assert.equal(dialog.querySelector(".rv-sure-lbl")?.textContent, "The exact request");
  assert.equal(dialog.querySelector("pre")?.textContent, sure.request);
  assert.equal(dialog.querySelector(".rv-sure-small")?.textContent, CANCEL_DEFAULT);
  assert.equal(CANCEL_DEFAULT, "Cancel is the default: Enter or Esc cancels.");
  const cancel = dialog.querySelector<HTMLButtonElement>(".rv-sure-cancel");
  const yes = dialog.querySelector<HTMLButtonElement>(".rv-sure-yes");
  assert.equal(cancel?.textContent, "Cancel");
  assert.equal(yes?.textContent, "Yes, send it");
  assert.ok(!yes?.classList.contains("rv-sure-red"));
  // Cancel has the focus once drawn.
  await Promise.resolve();
  assert.equal(window.document.activeElement, cancel);
  // The focus stays inside: Tab and Shift+Tab go between Cancel and Yes, and press nothing.
  const tab = (shift: boolean) => window.document.activeElement?.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Tab", shiftKey: shift, bubbles: true, cancelable: true }));
  tab(false);
  assert.equal(window.document.activeElement, yes);
  tab(false);
  assert.equal(window.document.activeElement, cancel);
  tab(true);
  assert.equal(window.document.activeElement, yes);
  tab(true);
  assert.equal(window.document.activeElement, cancel);
  assert.equal(pressed.length, 0);
  // Esc and Enter cancel; a click outside the dialog cancels, inside it does not.
  dialog.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
  dialog.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  dialog.click();
  assert.equal(part.className, "rv-sure-bg");
  part.click();
  cancel?.click();
  yes?.click();
  assert.deepEqual(pressed, [{ does: "try-cancel" }, { does: "try-cancel" }, { does: "try-cancel" }, { does: "try-cancel" }, { does: "try-yes" }]);
  // Enter on Yes itself is Yes's own (the browser clicks it): not a cancel.
  yes?.dispatchEvent(new window.KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
  assert.equal(pressed.length, 5);
  // Red for x-destructive.
  const red = drawn({ ...sure, red: true, yes: "Yes, apply now" }).part;
  assert.ok(red.querySelector(".rv-sure-what")?.classList.contains("rv-sure-danger"));
  assert.ok(red.querySelector(".rv-sure-yes")?.classList.contains("rv-sure-red"));
  assert.equal(red.querySelector(".rv-sure-yes")?.textContent, "Yes, apply now");
});
