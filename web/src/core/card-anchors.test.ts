// Anchors within a model card (card-anchors.ts; S-3.14, D-113; the owner's
// answer, OVERNIGHT-DECISIONS.md 161): headings get names of their own, a
// click on a `#name` link scrolls to that heading inside the card, and the
// page's address never changes. In jsdom, a test-only document for Node
// (OVERNIGHT-DECISIONS.md entry 66), which follows `#name` links as a
// browser does but cannot scroll, so the tests watch the scrolling asked.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { anchorTarget, followAnchors, headingName, headingNames } from "./card-anchors.ts";

/** The page's address in these tests, on its Discover screen. */
const PAGE = "http://127.0.0.1:52011/config/#/discover";

/** A page at `PAGE` showing the cleaned card `html`, with its anchors followed. */
function page(html: string) {
  const dom = new JSDOM("<!doctype html><html><body></body></html>", { url: PAGE });
  const document = dom.window.document;
  const body = document.createElement("div");
  body.innerHTML = html;
  document.body.append(body);
  followAnchors(body as unknown as HTMLElement);
  const scrolled: string[] = [];
  for (const heading of Array.from(body.querySelectorAll("h1, h2, h3, h4, h5, h6"))) {
    Reflect.set(heading, "scrollIntoView", () => scrolled.push(heading.textContent ?? ""));
  }
  /** Clicks the link whose text is `text`; whether the click was let through. */
  const click = (text: string): boolean => {
    const link = Array.from(body.querySelectorAll("a")).find((found) => found.textContent === text);
    assert.notEqual(link, undefined, text);
    const event = new dom.window.MouseEvent("click", { bubbles: true, cancelable: true });
    return link?.dispatchEvent(event) ?? false;
  };
  return { dom, body, scrolled, click };
}

/** A card as the cleaning gives it (card.ts): no `id`s, a screen address without its address. */
const CARD = [
  '<p><a href="#usage" rel="noopener noreferrer">Usage</a> <a href="#Model-Details" rel="noopener noreferrer">Details</a>',
  '<a href="#usage-1" rel="noopener noreferrer">Again</a> <a href="#%C3%A9t%C3%A9-notes" rel="noopener noreferrer">Quoted</a>',
  '<a href="#missing" rel="noopener noreferrer">Nowhere</a> <a rel="noopener noreferrer" target="_blank">Screen</a></p>',
  "<h1>Model Details</h1>",
  "<h2>Usage</h2>",
  "<h2>Usage</h2>",
  "<h3>Été notes!</h3>",
].join("\n");

test("s3_14_card_headings_get_names_of_their_own", () => {
  assert.equal(headingName("Model Details"), "model-details");
  assert.equal(headingName("  How to use (Python)?  "), "how-to-use-python");
  assert.equal(headingName("Été notes!"), "été-notes");
  assert.equal(headingName("snake_case & co."), "snake_case--co");
  const { body, click } = page(CARD);
  const before = body.innerHTML;
  assert.deepEqual([...headingNames(body).keys()], ["model-details", "usage", "usage-1", "été-notes"]);
  click("Usage");
  // The names stay in the page's code: nothing is written into the card.
  assert.equal(body.innerHTML, before);
  assert.equal(body.querySelector("[id], [name]"), null);
});

test("s3_14_an_anchor_in_a_card_scrolls_to_its_heading_inside_the_card", () => {
  const { body, scrolled, click } = page(CARD);
  for (const text of ["Usage", "Details", "Again", "Quoted"]) {
    assert.equal(click(text), false, `${text}: the browser does not follow it`);
  }
  assert.deepEqual(scrolled, ["Usage", "Model Details", "Usage", "Été notes!"]);
  assert.equal(anchorTarget(body, "#usage-1"), body.querySelectorAll("h2")[1]);
  assert.equal(anchorTarget(body, "  #usage\n"), body.querySelector("h2"));
  assert.equal(anchorTarget(body, "#/local"), null);
  assert.equal(anchorTarget(body, "#"), null);
  assert.equal(anchorTarget(body, "#%E0%A4%A"), null, "a broken escape names no heading");
});

test("s3_14_an_anchor_click_never_changes_the_pages_address", () => {
  const { dom, scrolled, click } = page(CARD);
  assert.equal(click("Usage"), false);
  assert.equal(click("Nowhere"), false, "a name no heading has does nothing");
  assert.equal(dom.window.location.href, PAGE);
  assert.deepEqual(scrolled, ["Usage"]);
  // Other links are left to the browser: a screen address is plain text,
  // an outside link opens in a new tab (card.ts).
  assert.equal(click("Screen"), true);
  assert.equal(dom.window.location.href, PAGE);
});
