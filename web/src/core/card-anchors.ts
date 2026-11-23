// Anchors within a model card (S-3.14, D-113; the owner's answer,
// OVERNIGHT-DECISIONS.md 161, updating 135): a `#name` link in a card
// scrolls to that heading inside the card. The cleaning removes every `id`
// (card.ts), so headings get names of their own here, read from their text
// as GitHub names them (lower case, punctuation dropped, spaces as `-`, a
// repeated name followed by `-1`, `-2`, …); the names are never written
// into the page, so a card can name nothing of the page's own. A click on
// such a link never changes the page's address (which would open another
// screen, S-20.7); a link to a name no heading has does nothing.

import { anchorInText, readAddress } from "./card.ts";

/** The name a heading whose text is `text` is reached by, before repeats are told apart. */
export function headingName(text: string): string {
  return text
    .trim()
    .toLowerCase()
    .replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "")
    .replace(/ /g, "-");
}

/** The headings of `card` by name, in the card's order. */
export function headingNames(card: ParentNode): Map<string, Element> {
  const names = new Map<string, Element>();
  for (const heading of Array.from(card.querySelectorAll("h1, h2, h3, h4, h5, h6"))) {
    const base = headingName(heading.textContent ?? "");
    let name = base;
    for (let repeat = 1; names.has(name); repeat += 1) {
      name = `${base}-${repeat}`;
    }
    names.set(name, heading);
  }
  return names;
}

/** The heading of `card` the anchor `href` leads to, or `null` (not an anchor within the text, or no such heading). */
export function anchorTarget(card: ParentNode, href: string): Element | null {
  if (!anchorInText(href)) {
    return null;
  }
  const fragment = readAddress(href).slice(1);
  let name = fragment;
  try {
    name = decodeURIComponent(fragment);
  } catch {
    // A broken escape is read as written.
  }
  const names = headingNames(card);
  return names.get(name) ?? names.get(name.toLowerCase()) ?? null;
}

/** Makes a click on an anchor within the text of the card shown in `body` scroll to its heading, the page's address unchanged. */
export function followAnchors(body: HTMLElement): void {
  body.addEventListener("click", (event) => {
    const clicked = event.target as Partial<Element> | null;
    const link = clicked?.closest?.("a[href]");
    const href = link?.getAttribute("href");
    if (link == null || href == null || !body.contains(link) || !anchorInText(href)) {
      return;
    }
    event.preventDefault();
    anchorTarget(body, href)?.scrollIntoView({ block: "start" });
  });
}
