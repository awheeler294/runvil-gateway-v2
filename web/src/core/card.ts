// Model cards (S-17.14, S-20.16, S-3.14, R-75): a repo's card from
// `GET /admin/hf/model/{owner}/{name}/readme`, its leading front matter
// removed, turned from Markdown into HTML by marked, then cleaned by
// DOMPurify before anything of it reaches the page. Anyone can write a
// card, so the cleaning keeps only the allow-listed tags and attributes
// below: scripts, frames, forms, styles, pictures in SVG, every `on…`,
// `style`, `class`, `id` and `data-` attribute are dropped. DOMPurify parses
// in an inert document of its own and gives back the cleaned nodes, never
// HTML text to parse again. Links keep their address only when it is an
// anchor within the text (a click scrolls to its heading in the card,
// card-anchors.ts), or leads to
// `http:`, `https:` or `mailto:` outside the Gateway's own pages (a link to
// one of those, relative or on the page's origin, shows as plain text:
// DECISIONS.md D-113 and the owner's answer, OVERNIGHT-DECISIONS.md 69 b);
// outside links open in a new tab
// without telling the site where they came from;
// pictures keep theirs only for `https:` (the only outside pictures the
// page's policy loads, S-3.13). Where DOMPurify cannot run, nothing is
// shown (OVERNIGHT-DECISIONS.md, entries 66 and 67).

import createDOMPurify, { type DOMPurify, type WindowLike } from "dompurify";
import { Marked } from "marked";

/** The tags a cleaned card keeps: what Markdown makes, and plain layout. */
export const TAGS: readonly string[] = [
  "a",
  "b",
  "blockquote",
  "br",
  "caption",
  "code",
  "del",
  "details",
  "div",
  "em",
  "h1",
  "h2",
  "h3",
  "h4",
  "h5",
  "h6",
  "hr",
  "i",
  "img",
  "kbd",
  "li",
  "ol",
  "p",
  "pre",
  "s",
  "span",
  "strong",
  "sub",
  "summary",
  "sup",
  "table",
  "tbody",
  "td",
  "tfoot",
  "th",
  "thead",
  "tr",
  "ul",
];

/** The attributes a cleaned card keeps (links' `target` and `rel` are the page's own). */
export const ATTRIBUTES: readonly string[] = ["align", "alt", "colspan", "height", "href", "rowspan", "src", "start", "title", "width"];

/** The hint beside a table or code too wide for the panel (S-20.16). */
export const SIDEWAYS = "Scroll sideways for more";

/** Where a card's addresses are read from when the page's own address is not known. */
const BASE = "http://page.invalid/config/";

/** The schemes a link may lead to (S-3.14). */
const LINK_SCHEMES = new Set(["http:", "https:", "mailto:"]);

/** `text` without leading front matter: a first line `---`, through the next line `---`. */
export function withoutFrontMatter(text: string): string {
  const body = text.startsWith("﻿") ? text.slice(1) : text;
  const lines = body.split("\n");
  if (lines[0]?.trimEnd() !== "---") {
    return body;
  }
  const end = lines.findIndex((line, at) => at > 0 && line.trimEnd() === "---");
  return end === -1 ? body : lines.slice(end + 1).join("\n");
}

/** `markdown` as HTML, not yet clean; raw HTML in it is kept for the cleaning. */
export function markdownToHtml(markdown: string): string {
  return new Marked({ gfm: true, breaks: false }).parse(markdown, { async: false });
}

/** `address` read as the browser reads it, against the page's address `page`; `null` when it cannot be. */
function resolved(address: string, page: string = BASE): URL | null {
  try {
    return new URL(address, page);
  } catch {
    return null;
  }
}

/** The page's address `page` read, or `BASE` when it cannot be or has no origin of its own. */
function pageAddress(page: string): URL {
  const url = resolved(page);
  return url !== null && url.origin !== "null" ? url : new URL(BASE);
}

/** `href` read as the browser reads it: tabs and line breaks dropped, spaces at either end ignored. */
export function readAddress(href: string): string {
  return href.replace(/[\t\n\r]/g, "").replace(/^[\u0000- ]+|[\u0000- ]+$/g, "");
}

/**
 * Whether `href` is an anchor within the text itself (S-3.14, DECISIONS.md
 * D-113): `#` and a name, read as the browser reads it ([`readAddress`]),
 * but not one of the page's screen addresses, `#/...` (S-20.7), and not a
 * bare `#`. A click on one scrolls to its heading in the card
 * (card-anchors.ts).
 */
export function anchorInText(href: string): boolean {
  const read = readAddress(href);
  return read.startsWith("#") && read.length > 1 && read[1] !== "/";
}

/**
 * Whether a link to `href`, in the page at `page`, keeps its address
 * (S-3.14): an anchor within the text ([`anchorInText`]), or `http:`,
 * `https:` or `mailto:`, but never one of the Gateway's
 * own pages, which would open with the page's sign-in. Own pages are every
 * other relative address (a path, `?query` or a screen address `#/...`)
 * and every absolute one
 * on the page's origin or on a loopback address (the Gateway runs on this
 * computer, so it may be reached under another spelling there, or from
 * Workshop's panel, whose origin is Workshop's); such a link is shown as
 * plain text (D-113; the loopback rule is the owner's answer,
 * OVERNIGHT-DECISIONS.md 69 b, kept). A protocol-relative `//other.host/…` is an
 * outside link.
 */
export function linkAllowed(href: string, page: string = BASE): boolean {
  if (anchorInText(href)) {
    return true;
  }
  const base = pageAddress(page);
  const url = resolved(href, base.href);
  return url !== null && LINK_SCHEMES.has(url.protocol) && url.origin !== base.origin && !loopback(url.hostname);
}

/** Whether `host` (as a URL spells it) names this computer: `localhost`, `*.localhost`, 127.0.0.0/8 or `[::1]`, IPv4-mapped too. */
function loopback(host: string): boolean {
  const name = host.toLowerCase();
  return (
    name === "localhost" ||
    name.endsWith(".localhost") ||
    /^127\.\d+\.\d+\.\d+$/.test(name) ||
    name === "[::1]" ||
    /^\[::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}\]$/.test(name)
  );
}

/** Whether a picture at `src` keeps its address: `https:` only. */
export function pictureAllowed(src: string): boolean {
  return resolved(src)?.protocol === "https:";
}

/** Cleans HTML into nodes owned by DOMPurify's inert document; they belong to the page only once added to it. */
export type Cleaner = (html: string) => DocumentFragment;

/** The links' and pictures' own rules, after DOMPurify's checks, for the page at `page`. */
function finish(node: Element, page: string): void {
  const tag = node.tagName.toLowerCase();
  if (tag === "a") {
    const href = node.getAttribute("href");
    if (href !== null && !linkAllowed(href, page)) {
      node.removeAttribute("href");
    }
    // An anchor within the text stays in the card; a new tab would open
    // the Gateway's own page (D-113).
    if (href !== null && anchorInText(href)) {
      node.removeAttribute("target");
    } else {
      node.setAttribute("target", "_blank");
    }
    node.setAttribute("rel", "noopener noreferrer");
  } else if (tag === "img") {
    const src = node.getAttribute("src");
    if (src !== null && !pictureAllowed(src)) {
      node.removeAttribute("src");
    }
    node.setAttribute("referrerpolicy", "no-referrer");
  }
}

/** A cleaner for `window`, whose page is at `page`, or `null` where DOMPurify cannot run (it would then clean nothing). */
export function makeCleaner(window: WindowLike, page: string): Cleaner | null {
  const purify: DOMPurify = createDOMPurify(window);
  if (!purify.isSupported) {
    return null;
  }
  purify.addHook("afterSanitizeAttributes", (node) => finish(node, page));
  return (html) =>
    purify.sanitize(html, {
      ALLOWED_TAGS: [...TAGS],
      ALLOWED_ATTR: [...ATTRIBUTES],
      ALLOW_DATA_ATTR: false,
      ALLOW_ARIA_ATTR: false,
      ALLOW_UNKNOWN_PROTOCOLS: false,
      ALLOW_SELF_CLOSE_IN_ATTR: false,
      SAFE_FOR_TEMPLATES: false,
      WHOLE_DOCUMENT: false,
      RETURN_DOM_FRAGMENT: true,
    });
}

/** The card `markdown` ready to show: front matter removed, Markdown rendered, cleaned; `null` when it cannot be. */
export function cleanCard(markdown: string, clean: Cleaner): DocumentFragment | null {
  try {
    return clean(markdownToHtml(withoutFrontMatter(markdown)));
  } catch {
    return null;
  }
}

/**
 * Puts each outermost table and code block of `card` in a box that scrolls
 * sideways, after a hint (hidden until the box is found too wide); gives
 * the boxes with their hints.
 */
export function wrapWide(card: DocumentFragment | Element): { box: HTMLElement; hint: HTMLElement }[] {
  const document = card.ownerDocument;
  if (document === null) {
    return [];
  }
  const wrapped: { box: HTMLElement; hint: HTMLElement }[] = [];
  for (const wide of Array.from(card.querySelectorAll("table, pre"))) {
    if (wide.parentElement?.closest("table, pre") != null || wide.parentNode === null) {
      continue;
    }
    const hint = document.createElement("p");
    hint.className = "rv-card-hint";
    hint.textContent = SIDEWAYS;
    hint.hidden = true;
    const box = document.createElement("div");
    box.className = "rv-card-wide";
    wide.parentNode.insertBefore(hint, wide);
    wide.parentNode.insertBefore(box, wide);
    box.append(wide);
    wrapped.push({ box, hint });
  }
  return wrapped;
}
