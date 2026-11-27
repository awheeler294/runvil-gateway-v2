// The folder window as drawn (folder-window-draw.ts; S-20.41, S-20.29, the
// approved sketches): "Choose a folder", the folder shown, "← Up", each
// subfolder, "No folders here", a message inside the window, "Show hidden
// folders", "Use this folder" and Cancel; every value from the Gateway set
// as text, and no form (Workshop's frame is sandboxed without forms). In
// jsdom, a test-only document for Node (OVERNIGHT-DECISIONS.md entry 66).

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { WINDOW_TITLE, type WindowView, drawFolderWindow } from "./folder-window-draw.ts";

const VIEW: WindowView = {
  where: "C:\\Users\\<b>me</b>",
  up: true,
  folders: ["Models", "<img src=x onerror=alert(1)>"],
  empty: false,
  hidden: false,
  canUse: true,
  message: null,
  busy: false,
};

function drawn() {
  const dom = new JSDOM("<!doctype html><html><body></body></html>");
  const document = dom.window.document;
  const done: string[] = [];
  const made = drawFolderWindow(document as unknown as Document, {
    up: () => void done.push("up"),
    open: (index) => void done.push(`open ${index}`),
    showHidden: (on) => void done.push(`hidden ${on}`),
    choose: () => {
      done.push("choose");
      return Promise.resolve();
    },
    cancel: () => void done.push("cancel"),
  });
  document.body.append(made.element as unknown as Node);
  const all = (selector: string) => [...made.element.querySelectorAll<HTMLElement>(selector)];
  const one = (selector: string): HTMLElement => {
    const found = made.element.querySelector<HTMLElement>(selector);
    assert.ok(found !== null, selector);
    return found;
  };
  return { dom, document, made, done, all, one };
}

test("s20_41_s20_29_the_window_as_the_sketch_draws_it_all_as_text", () => {
  const { document, made, done, all, one } = drawn();
  made.show(VIEW);
  assert.equal(WINDOW_TITLE, "Choose a folder");
  const dialog = one("[role='dialog']");
  assert.equal(dialog.getAttribute("aria-modal"), "true");
  assert.equal(one(".rv-folders-modal-title").textContent, "Choose a folder");
  assert.equal(one(".rv-folders-crumbs").textContent, "C:\\Users\\<b>me</b>");
  assert.deepEqual(
    all(".rv-folders-entry").map((entry) => entry.textContent),
    ["← Up", "📁 Models", "📁 <img src=x onerror=alert(1)>"],
  );
  assert.equal(document.querySelector("img"), null, "markup is shown as text");
  assert.equal(document.querySelector("b"), null);
  assert.equal(document.querySelector("form"), null, "a form never submits in Workshop's sandboxed frame");
  assert.equal(one(".rv-folders-message").hidden, true);
  assert.equal(one(".rv-folders-hidden").textContent, " Show hidden folders");
  assert.equal(one(".rv-folders-use").textContent, "Use this folder");
  assert.equal((one(".rv-folders-use") as HTMLButtonElement).disabled, false);
  assert.equal(one(".rv-folders-cancel").textContent, "Cancel");
  for (const button of all("button")) {
    assert.equal((button as HTMLButtonElement).type, "button");
  }

  all(".rv-folders-entry")[0]?.click();
  all(".rv-folders-entry")[2]?.click();
  const box = one(".rv-folders-hidden input") as HTMLInputElement;
  box.checked = true;
  box.dispatchEvent(new (document.defaultView as unknown as typeof globalThis).Event("change"));
  one(".rv-folders-use").click();
  one(".rv-folders-cancel").click();
  assert.deepEqual(done, ["up", "open 1", "hidden true", "choose", "cancel"]);
});

test("s20_41_this_pc_no_folders_and_a_message_inside_the_window", () => {
  const { all, one, made } = drawn();
  made.show({ ...VIEW, where: "This PC", up: false, folders: ["C:\\", "D:\\"], canUse: false });
  assert.deepEqual(
    all(".rv-folders-entry").map((entry) => entry.textContent),
    ["📁 C:\\", "📁 D:\\"],
  );
  assert.equal((one(".rv-folders-use") as HTMLButtonElement).disabled, true, "greyed at This PC");

  made.show({ ...VIEW, folders: [], empty: true, hidden: true, message: "<i>Permission denied reading X</i>" });
  assert.equal(one(".rv-folders-empty").textContent, "No folders here");
  assert.equal(one(".rv-folders-message").hidden, false);
  assert.equal(one(".rv-folders-message").textContent, "<i>Permission denied reading X</i>");
  assert.equal(one(".rv-folders-message").getAttribute("role"), "alert");
  assert.equal((one(".rv-folders-hidden input") as HTMLInputElement).checked, true);
});
