// Draws a provider's or a connection's mark (logos.ts; decision 478), for
// Add a model, Remote (S-20.19) and the Remote page (S-20.14): the logo,
// one of the page's own files, unchanged on its tile (dark, or light where
// its guidelines need it, rounded for Soniox), or the two letters. Its
// tiles are in mark.css.

import { element } from "./frame.ts";
import type { Mark } from "./logos.ts";

import "./mark.css";

/** A mark in a tile of class `className` (`rv-prov-mark` in a list, `rv-prov-dlogo` in a panel): its logo (`size` pixels), or two letters. */
export function markElement(mark: Mark, className: string, size: number): HTMLElement {
  const tile = element("span", className);
  tile.setAttribute("aria-hidden", "true");
  if (mark.kind === "letters") {
    tile.append(element("span", "rv-prov-letters", mark.text));
    return tile;
  }
  if (mark.tile === "light") {
    tile.classList.add("rv-prov-light");
  }
  const image = element("img", mark.rounded ? "rv-prov-logo rv-prov-rounded" : "rv-prov-logo");
  image.alt = "";
  image.width = size;
  image.height = size;
  image.src = mark.file;
  tile.append(image);
  return tile;
}
