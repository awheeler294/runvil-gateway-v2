// Draws the selected repo's "README" (S-20.16): its model card, cleaned
// (core/card.ts, S-3.14) before it is put on the page, with "Scroll sideways
// for more" above each table or code block too wide for the panel, and its
// anchors scrolling to their headings inside it (card-anchors.ts). A card
// still asked, missing (404), failed or that cannot be cleaned is left out.
// The card is drawn again only when its text changes; the stop ends the
// watch on the wide blocks' sizes.

import { followAnchors } from "../../core/card-anchors.ts";
import { type Cleaner, cleanCard, makeCleaner, wrapWide } from "../../core/card.ts";
import { element } from "../../core/frame.ts";
import type { Stop } from "../../core/store.ts";

/** The card's part of the panel. */
export interface CardPart {
  readonly element: HTMLElement;
  /** Shows `markdown` (`null`: no card to show). */
  show(markdown: string | null): void;
  readonly stop: Stop;
}

/** Makes the card's part; it starts hidden. */
export function drawCard(): CardPart {
  const part = element("section", "rv-card-part");
  part.hidden = true;
  const title = element("h3", "rv-q-title rv-card-title", "README");
  const body = element("div", "rv-card");
  followAnchors(body);
  part.append(title, body);
  let shown: string | null = null;
  let cleaner: Cleaner | null | undefined;
  let watcher: ResizeObserver | undefined;

  const unwatch = (): void => {
    watcher?.disconnect();
    watcher = undefined;
  };

  return {
    element: part,
    show(markdown) {
      if (markdown === shown) {
        return;
      }
      shown = markdown;
      unwatch();
      cleaner ??= makeCleaner(window, window.location.href);
      const card = markdown === null || cleaner === null ? null : cleanCard(markdown, cleaner);
      if (card === null) {
        body.replaceChildren();
        part.hidden = true;
        return;
      }
      const wide = wrapWide(card);
      body.replaceChildren(card);
      part.hidden = false;
      const measure = (): void => {
        for (const { box, hint } of wide) {
          hint.hidden = box.scrollWidth <= box.clientWidth + 1;
        }
      };
      if (wide.length > 0) {
        watcher = new ResizeObserver(measure);
        for (const { box } of wide) {
          watcher.observe(box);
        }
      }
    },
    stop: unwatch,
  };
}
