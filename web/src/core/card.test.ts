// Model cards (card.ts, S-20.16, S-3.14, R-75): front matter removed,
// Markdown rendered, and the cleaning proven against hostile cards in
// jsdom, a test-only document for Node (OVERNIGHT-DECISIONS.md entry 66):
// scripts, event handlers, `javascript:` and `data:` addresses, frames,
// objects, forms, styles, SVG and MathML tricks, raw HTML inside Markdown,
// while allowed formatting survives. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { JSDOM } from "jsdom";

import { ATTRIBUTES, type Cleaner, SIDEWAYS, TAGS, anchorInText, cleanCard, linkAllowed, makeCleaner, markdownToHtml, pictureAllowed, withoutFrontMatter, wrapWide } from "./card.ts";

/** The page's address in these tests, as the Gateway serves it. */
const PAGE = "http://127.0.0.1:52011/config/";

const dom = new JSDOM("<!doctype html><html><body></body></html>");
const made = makeCleaner(dom.window as unknown as Parameters<typeof makeCleaner>[0], PAGE);
if (made === null) {
  throw new Error("DOMPurify does not run in jsdom");
}
const clean: Cleaner = made;

/** The card `markdown` cleaned, in a `<div>` of jsdom's document. */
function shown(markdown: string): HTMLElement {
  const fragment = cleanCard(markdown, clean);
  assert.notEqual(fragment, null);
  const box = dom.window.document.createElement("div");
  if (fragment !== null) {
    box.append(fragment);
  }
  return box;
}

/** Every attribute name in `box`. */
function attributeNames(box: HTMLElement): Set<string> {
  const names = new Set<string>();
  for (const element of Array.from(box.querySelectorAll("*"))) {
    for (const attribute of Array.from(element.attributes)) {
      names.add(attribute.name.toLowerCase());
    }
  }
  return names;
}

/** Fails when `box` holds anything outside the allow-list, or anything that runs. */
function onlyAllowed(box: HTMLElement): void {
  for (const element of Array.from(box.querySelectorAll("*"))) {
    assert.ok(TAGS.includes(element.tagName.toLowerCase()), `kept <${element.tagName}>: ${box.innerHTML}`);
  }
  const own = new Set([...ATTRIBUTES, "target", "rel", "referrerpolicy"]);
  for (const name of attributeNames(box)) {
    assert.ok(own.has(name), `kept the attribute ${name}: ${box.innerHTML}`);
  }
  for (const link of Array.from(box.querySelectorAll("a[href]"))) {
    assert.ok(linkAllowed(link.getAttribute("href") ?? "", PAGE), link.outerHTML);
  }
  for (const picture of Array.from(box.querySelectorAll("img[src]"))) {
    assert.ok(pictureAllowed(picture.getAttribute("src") ?? ""), picture.outerHTML);
  }
  assert.doesNotMatch(box.innerHTML, /javascript:|vbscript:|data:text|<script|<style|onerror|onload|onclick/i);
}

test("s20_16_the_leading_front_matter_is_removed", () => {
  assert.equal(withoutFrontMatter("---\nlicense: mit\ntags:\n- a\n---\n# Card\n"), "# Card\n");
  assert.equal(withoutFrontMatter("\uFEFF---\r\nlicense: mit\r\n---\r\nText"), "Text");
  assert.equal(withoutFrontMatter("# Card\n---\nnot front matter\n---\n"), "# Card\n---\nnot front matter\n---\n");
  assert.equal(withoutFrontMatter("---\nnever closed\n# Card"), "---\nnever closed\n# Card");
  assert.equal(withoutFrontMatter(""), "");
  const box = shown("---\nlicense: apache-2.0\n---\n# Title\n");
  assert.equal(box.textContent?.includes("license"), false);
  assert.equal(box.querySelector("h1")?.textContent, "Title");
});

test("s20_16_s3_14_allowed_formatting_survives", () => {
  const box = shown(
    [
      "# One",
      "## Two",
      "Some *emphasis*, **strong**, ~~gone~~ and `code`.",
      "",
      "- a",
      "- b",
      "",
      "3. c",
      "",
      "> quoted",
      "",
      "| Name | Size |",
      "|:-----|-----:|",
      "| q4 | 2 GB |",
      "",
      "```python",
      "print('hi')",
      "```",
      "",
      "[site](https://example.com/x?a=1) [mail](mailto:a@example.com) [part](#usage) [file](docs/usage.md)",
      "",
      "![logo](https://example.com/logo.png \"Logo\")",
      "",
      "---",
      "",
      '<div align="center"><img src="https://example.com/b.png" width="200" alt="banner"></div>',
      "",
      "<details><summary>More</summary>Hidden <sup>1</sup> <sub>2</sub> <kbd>Ctrl</kbd></details>",
    ].join("\n"),
  );
  onlyAllowed(box);
  assert.equal(box.querySelector("h1")?.textContent, "One");
  assert.equal(box.querySelector("h2")?.textContent, "Two");
  assert.equal(box.querySelector("em")?.textContent, "emphasis");
  assert.equal(box.querySelector("strong")?.textContent, "strong");
  assert.equal(box.querySelector("del")?.textContent, "gone");
  assert.equal(box.querySelectorAll("ul li").length, 2);
  assert.equal(box.querySelector("ol")?.getAttribute("start"), "3");
  assert.equal(box.querySelector("blockquote")?.textContent?.trim(), "quoted");
  assert.deepEqual(
    Array.from(box.querySelectorAll("th")).map((cell) => [cell.textContent, cell.getAttribute("align")]),
    [
      ["Name", "left"],
      ["Size", "right"],
    ],
  );
  assert.equal(box.querySelector("pre code")?.textContent, "print('hi')\n");
  assert.equal(box.querySelector("hr") !== null, true);
  const links = Array.from(box.querySelectorAll("a")).map((link) => [link.getAttribute("href"), link.getAttribute("target"), link.getAttribute("rel")]);
  assert.deepEqual(links, [
    ["https://example.com/x?a=1", "_blank", "noopener noreferrer"],
    ["mailto:a@example.com", "_blank", "noopener noreferrer"],
    // An anchor within the text stays a link, in the same tab (D-113).
    ["#usage", null, "noopener noreferrer"],
    [null, "_blank", "noopener noreferrer"],
  ]);
  const pictures = Array.from(box.querySelectorAll("img")).map((img) => [img.getAttribute("src"), img.getAttribute("alt"), img.getAttribute("referrerpolicy")]);
  assert.deepEqual(pictures, [
    ["https://example.com/logo.png", "logo", "no-referrer"],
    ["https://example.com/b.png", "banner", "no-referrer"],
  ]);
  assert.equal(box.querySelector("img[title]")?.getAttribute("title"), "Logo");
  assert.equal(box.querySelector("div")?.getAttribute("align"), "center");
  assert.equal(box.querySelector("details summary")?.textContent, "More");
  assert.equal(box.querySelector("kbd")?.textContent, "Ctrl");
});

test("s3_14_r75_scripts_and_event_handlers_are_removed", () => {
  const box = shown(
    [
      "# Card <script>window.x = 1</script>",
      "",
      "<script src=https://evil.example/x.js></script>",
      '<img src="https://example.com/a.png" onerror="alert(1)" onload="alert(2)">',
      '<p onclick="alert(3)" onmouseover="alert(4)">text</p>',
      '<a href="https://example.com" onfocus="alert(5)" autofocus>link</a>',
      "<details open ontoggle=alert(6)><summary>s</summary></details>",
      "<body onload=alert(7)>",
      "<noscript><p title=\"</noscript><img src=x onerror=alert(8)>\"></noscript>",
      "<template><script>alert(9)</script></template>",
    ].join("\n"),
  );
  onlyAllowed(box);
  assert.equal(box.querySelector("p")?.textContent, "text");
  assert.equal(box.querySelector("a")?.textContent, "link");
});

test("s3_14_r75_javascript_and_data_addresses_lose_their_address", () => {
  const box = shown(
    [
      "[a](javascript:alert(1)) [b](JaVaScRiPt:alert(2)) [c](data:text/html,<script>alert(3)</script>)",
      "[d](vbscript:msgbox) [e](file:///C:/Windows) [f](blob:https://x/y) [g](  javascript:alert(4))",
      "<a href=\"java&#x09;script:alert(5)\">h</a> <a href=\"&#106;avascript:alert(6)\">i</a>",
      "<a href=\"\njavascript:alert(7)\">j</a> <a href=\"data:image/png;base64,AAAA\">k</a>",
      "![l](data:image/svg+xml;base64,PHN2Zz4=) ![m](javascript:alert(8)) ![n](http://example.com/a.png) ![o](pics/a.png)",
      "<img src=\"//example.com/p.png\" alt=\"p\">",
    ].join("\n"),
  );
  onlyAllowed(box);
  assert.equal(box.querySelectorAll("a[href]").length, 0, box.innerHTML);
  assert.equal(box.querySelectorAll("a").length, 11);
  assert.equal(box.querySelectorAll("img[src]").length, 0, box.innerHTML);
});

test("s3_14_links_to_the_pages_own_pages_are_shown_as_plain_text", () => {
  // The owner's answer to OVERNIGHT-DECISIONS.md 69 b, then D-113: no link
  // in a card opens one of the Gateway's own pages with the page's sign-in;
  // an anchor within the text stays a link, a screen address (`#/...`)
  // does not.
  const box = shown(
    [
      "[usage](#usage) [library](/admin/library) [file](docs/usage.md) [query](?q=1) [screen](#/discover) [top](#)",
      "[stop](http://127.0.0.1:52011/shutdown) [same](//127.0.0.1:52011/admin/status)",
      '<a href="../admin/system">system</a> <a href="">empty</a>',
      "[outside](//example.com/x) [site](https://example.com/)",
      // The Gateway runs on this computer: any loopback address may be it,
      // under another spelling or, in Workshop's panel, another origin.
      "[local](http://localhost:52011/admin/library) [six](http://[::1]:52011/admin/system)",
      "[other](https://127.0.0.2/x) [sub](http://gw.localhost:52011/) [mapped](http://[::ffff:127.0.0.1]:52011/)",
    ].join("\n"),
  );
  onlyAllowed(box);
  const links = Array.from(box.querySelectorAll("a")).map((link) => [link.textContent, link.getAttribute("href")]);
  assert.deepEqual(links, [
    ["usage", "#usage"],
    ["library", null],
    ["file", null],
    ["query", null],
    ["screen", null],
    ["top", null],
    ["stop", null],
    ["same", null],
    ["system", null],
    ["empty", null],
    ["outside", "//example.com/x"],
    ["site", "https://example.com/"],
    ["local", null],
    ["six", null],
    ["other", null],
    ["sub", null],
    ["mapped", null],
  ]);
  assert.doesNotMatch(box.innerHTML, /admin|shutdown|usage\.md|52011|127\.0\.0\.2/);
});

test("s3_14_r75_frames_objects_forms_and_page_tags_are_removed", () => {
  const box = shown(
    [
      '<iframe src="https://evil.example"></iframe>',
      '<frameset><frame src="https://evil.example"></frameset>',
      '<object data="https://evil.example/x.swf"></object><embed src="https://evil.example/x.swf">',
      '<form action="/shutdown" method="post"><input name="key" value="x"><button formaction="/admin/library/remove">Go</button></form>',
      '<input type="checkbox" checked> <select><option>o</option></select> <textarea>t</textarea>',
      '<base href="https://evil.example/"> <meta http-equiv="refresh" content="0;url=https://evil.example">',
      '<link rel="stylesheet" href="https://evil.example/x.css"> <portal src="https://evil.example"></portal>',
      '<video src="https://evil.example/v.mp4"></video><audio src="https://evil.example/a.mp3"></audio>',
      "- [x] a task",
    ].join("\n"),
  );
  onlyAllowed(box);
  assert.equal(box.textContent?.includes("a task"), true);
});

test("s3_14_r75_styles_classes_ids_and_data_attributes_are_removed", () => {
  const box = shown(
    [
      "<style>body { background: url(https://evil.example/track.png) }</style>",
      '<p style="background:url(https://evil.example/t.png)" class="rv-notice rv-q-download" id="app" name="x" data-action="remove" aria-label="x" tabindex="1">styled</p>',
      '<div style="position:fixed;inset:0">cover</div>',
      '<img src="https://example.com/a.png" srcset="https://evil.example/b.png 2x" usemap="#m" ismap>',
    ].join("\n"),
  );
  onlyAllowed(box);
  assert.deepEqual([...attributeNames(box)].sort(), ["referrerpolicy", "src"]);
  assert.equal(box.querySelector("p")?.textContent, "styled");
});

test("s3_14_r75_svg_and_mathml_tricks_are_removed", () => {
  const box = shown(
    [
      "<svg onload=alert(1)><script>alert(2)</script><a xlink:href=\"javascript:alert(3)\"><text>t</text></a>",
      '<animate attributeName="href" to="javascript:alert(4)"/><foreignObject><img src=x onerror=alert(5)></foreignObject>',
      '<use href="data:image/svg+xml,<svg id=x onload=alert(6)>"/></svg>',
      '<math><mtext><table><mglyph><style><img src=x onerror=alert(7)></style></mglyph></table></mtext></math>',
      '<math href="javascript:alert(8)">m</math>',
      "<svg><style><img src=x onerror=alert(9)></style></svg>",
    ].join("\n"),
  );
  onlyAllowed(box);
  assert.equal(box.querySelectorAll("svg, math, use, animate, foreignobject").length, 0);
});

test("s3_14_r75_raw_html_inside_markdown_is_cleaned_like_any_other", () => {
  const box = shown(
    [
      "Some **bold** <span onclick=alert(1)>inline</span> text.",
      "",
      "<div>",
      "",
      "*Markdown inside HTML* and [a link](javascript:alert(2))",
      "",
      "</div>",
      "",
      "| a | <img src=x onerror=alert(3)> |",
      "|---|---|",
      "| <script>alert(4)</script> | [x](https://example.com) |",
      "",
      "`<script>alert(5)</script>` stays text in code",
    ].join("\n"),
  );
  onlyAllowed(box);
  assert.equal(box.querySelector("span")?.textContent, "inline");
  assert.equal(box.querySelector("div em")?.textContent, "Markdown inside HTML");
  assert.equal(box.querySelector("code")?.textContent, "<script>alert(5)</script>");
  assert.equal(box.querySelector("td a")?.getAttribute("href"), "https://example.com");
});

test("s3_14_links_keep_only_http_https_and_mailto_and_never_the_pages_own_paths", () => {
  for (const good of ["https://example.com", "http://example.com/a", "HTTPS://EXAMPLE.COM", "mailto:a@b.c", "//example.com/x", "https://192.168.1.5/x"]) {
    assert.equal(linkAllowed(good, PAGE), true, good);
  }
  for (const bad of ["javascript:alert(1)", " javascript:alert(1)", "java\tscript:alert(1)", "\u0001javascript:alert(1)", "data:text/html,x", "vbscript:x", "file:///C:/x", "blob:https://a/b", "ftp://a/b", "tel:123", "http://[bad"]) {
    assert.equal(linkAllowed(bad, PAGE), false, JSON.stringify(bad));
  }
  // Anchors within the text itself stay links (S-3.14, D-113), with or
  // without the page's address known.
  for (const anchor of ["#part", " #part ", "#usage-2", "#%2Fdiscover", "#x/y"]) {
    assert.equal(linkAllowed(anchor, PAGE), true, JSON.stringify(anchor));
    assert.equal(anchorInText(anchor), true, JSON.stringify(anchor));
    assert.equal(linkAllowed(anchor), true, JSON.stringify(anchor));
  }
  // The page's own pages (the owner's answer to OVERNIGHT-DECISIONS.md
  // 69 b, D-113): every other relative address, a screen address (`#/...`,
  // also spelled with a tab or line break the browser drops) and a bare
  // `#`, any absolute one on the page's origin, and any on a loopback
  // address, which may be another Gateway or this one.
  const own = ["#/discover", "#", " # ", "#\t/discover", "\n#/local", "#\n/local", "docs/x.md", "./x", "../x", "/config/", "/admin/library", "?q=1", "", " /admin/library", "\\admin", "//127.0.0.1:52011/admin/library", "http://127.0.0.1:52011/shutdown", "HTTP://127.0.0.1:52011/config/#x", "http://127.0.0.1:9999/admin/library", "https://127.0.0.1:52011/config/", "http://localhost/x", "http://[::1]:1/x"];
  for (const ownPage of own) {
    assert.equal(linkAllowed(ownPage, PAGE), false, JSON.stringify(ownPage));
    assert.equal(anchorInText(ownPage), false, JSON.stringify(ownPage));
  }
  // With no page address known, other relative addresses are still the page's own.
  for (const ownPage of ["#/local", "docs/x.md", "/admin/library", "?q=1"]) {
    assert.equal(linkAllowed(ownPage), false, ownPage);
  }
  assert.equal(linkAllowed("https://example.com"), true);
  assert.equal(pictureAllowed("https://example.com/a.png"), true);
  for (const bad of ["http://example.com/a.png", "data:image/png;base64,AAAA", "pics/a.png", "/config/icons/runvil-icon.png", "//example.com/a.png", "javascript:x"]) {
    assert.equal(pictureAllowed(bad), false, bad);
  }
});

/** A card with the event handlers a browser would run by itself (picture error, SVG load) or on a click. */
const HANDLERS_CARD = [
  "# Card",
  "",
  '<img src="https://pictures.test/missing.png" onerror="rvCardRan()">',
  '<p onclick="rvCardRan()">raw paragraph</p>',
  '<svg onload="rvCardRan()"><text>svg</text></svg>',
  '<math><mtext><table><mglyph><style><img src=x onerror="rvCardRan()"></style></mglyph></table></mtext></math>',
  "<script>rvCardRan()</script>",
].join("\n");

/** What reached the page's own (live) document while a card was shown as draw-card.ts shows it. */
interface Touches {
  /** Card HTML given to the live document's parsing (`innerHTML`, `insertAdjacentHTML`, ranges, `write`), or `on…` attributes seen on its elements. */
  readonly live: string[];
  /** HTML given to `DOMParser`, whose documents have no browsing context and run nothing. */
  readonly inert: string[];
  /** How many of the card's handlers ran, events fired at every shown element included. */
  readonly ran: number;
}

/** Shows `HANDLERS_CARD` in a jsdom window that runs handlers, cleaned by the cleaner `make` gives, and watches the live document. */
function showWatched(make: (window: Window & typeof globalThis) => Cleaner | null): Touches {
  const page = new JSDOM("<!doctype html><html><body></body></html>", { url: PAGE, runScripts: "dangerously" });
  const { window } = page;
  const live: string[] = [];
  const inert: string[] = [];
  let ran = 0;
  Reflect.set(window, "rvCardRan", () => {
    ran += 1;
  });
  const own = (node: unknown): boolean => node instanceof window.Node && node.ownerDocument === window.document;
  const watch = (prototype: object, name: string, wrap: (original: (...args: unknown[]) => unknown) => (this: unknown, ...args: unknown[]) => unknown): void => {
    const original = Reflect.get(prototype, name) as (...args: unknown[]) => unknown;
    Reflect.set(prototype, name, wrap(original));
  };
  for (const name of ["innerHTML", "outerHTML"]) {
    const descriptor = Object.getOwnPropertyDescriptor(window.Element.prototype, name);
    const set = descriptor?.set;
    if (descriptor !== undefined && set !== undefined) {
      Object.defineProperty(window.Element.prototype, name, {
        ...descriptor,
        set(this: Element, value: string) {
          if (own(this) && /\bon[a-z]+\s*=/i.test(value)) {
            live.push(`${name}: ${value}`);
          }
          set.call(this, value);
        },
      });
    }
  }
  watch(window.Element.prototype, "insertAdjacentHTML", (original) =>
    function (this: unknown, ...args: unknown[]) {
      if (own(this)) {
        live.push(`insertAdjacentHTML: ${String(args[1])}`);
      }
      return original.apply(this, args);
    },
  );
  watch(window.Range.prototype, "createContextualFragment", (original) =>
    function (this: unknown, ...args: unknown[]) {
      live.push(`createContextualFragment: ${String(args[0])}`);
      return original.apply(this, args);
    },
  );
  watch(window.Document.prototype, "write", (original) =>
    function (this: unknown, ...args: unknown[]) {
      live.push(`write: ${args.join("")}`);
      return original.apply(this, args);
    },
  );
  watch(window.DOMParser.prototype, "parseFromString", (original) =>
    function (this: unknown, ...args: unknown[]) {
      inert.push(String(args[0]));
      return original.apply(this, args);
    },
  );
  const scan = (records: MutationRecord[]): void => {
    for (const record of records) {
      const nodes = record.type === "attributes" ? [record.target] : Array.from(record.addedNodes);
      for (const node of nodes) {
        if (node instanceof window.Element) {
          for (const element of [node, ...Array.from(node.querySelectorAll("*"))]) {
            for (const attribute of Array.from(element.attributes)) {
              if (attribute.name.toLowerCase().startsWith("on")) {
                live.push(`<${element.tagName} ${attribute.name}> in the page`);
              }
            }
          }
        }
      }
    }
  };
  // Records are read synchronously below (takeRecords), so the callback is never needed.
  const seen = new window.MutationObserver(scan);
  seen.observe(window.document, { subtree: true, childList: true, attributes: true });

  // As draw-card.ts does: clean, wrap the wide blocks, then add to the page.
  const clean = make(window);
  assert.notEqual(clean, null);
  const card = clean === null ? null : cleanCard(HANDLERS_CARD, clean);
  assert.notEqual(card, null);
  if (card !== null) {
    wrapWide(card);
    window.document.body.replaceChildren(card);
  }
  for (const element of Array.from(window.document.body.querySelectorAll("*"))) {
    for (const type of ["error", "load", "click"]) {
      element.dispatchEvent(new window.Event(type));
    }
  }
  scan(seen.takeRecords());
  seen.disconnect();
  window.close();
  return { live, inert, ran };
}

test("s3_14_r75_card_html_is_parsed_only_in_an_inert_document_and_runs_nothing", () => {
  const shownCard = showWatched((window) => makeCleaner(window as unknown as Parameters<typeof makeCleaner>[0], PAGE));
  assert.deepEqual(shownCard.live, [], "no card HTML reached the page's own document");
  assert.equal(shownCard.ran, 0, "no handler ran");
  assert.equal(shownCard.inert.length, 1, "the card was parsed once, by DOMPurify's DOMParser");
  assert.match(shownCard.inert[0] ?? "", /onerror/);

  // The watch would catch a cleaner that first parsed the card in the page's
  // own document (where Chrome runs, or checks, inline handlers).
  const leaky = showWatched((window) => {
    const cleaner = makeCleaner(window as unknown as Parameters<typeof makeCleaner>[0], PAGE);
    return cleaner === null
      ? null
      : (html: string) => {
          const parsed = window.document.createElement("div");
          parsed.innerHTML = html;
          return cleaner(parsed.innerHTML);
        };
  });
  assert.notDeepEqual(leaky.live, []);
});

test("s3_14_where_the_cleaning_cannot_run_nothing_is_shown", () => {
  // A window without a document: DOMPurify cannot clean there.
  assert.equal(makeCleaner({} as Parameters<typeof makeCleaner>[0], PAGE), null);
  const failing: Cleaner = () => {
    throw new Error("broken");
  };
  assert.equal(cleanCard("# x", failing), null);
});

test("s20_16_markdown_is_rendered_with_raw_html_kept_for_the_cleaning", () => {
  assert.equal(markdownToHtml("# a"), "<h1>a</h1>\n");
  assert.match(markdownToHtml("<b onclick=x>b</b>"), /onclick/);
  assert.match(markdownToHtml("line one\nline two"), /line one\nline two/);
});

test("s20_16_wide_tables_and_code_scroll_sideways_with_the_hint", () => {
  const box = shown(["| a |", "|---|", "| 1 |", "", "```", "code", "```", "", "<table><tr><td><table><tr><td>inner</td></tr></table></td></tr></table>"].join("\n"));
  const wrapped = wrapWide(box);
  assert.equal(wrapped.length, 3);
  for (const { box: wide, hint } of wrapped) {
    assert.equal(wide.className, "rv-card-wide");
    assert.equal(hint.textContent, SIDEWAYS);
    assert.equal(hint.hidden, true);
    assert.equal(hint.nextElementSibling, wide);
    assert.match(wide.firstElementChild?.tagName ?? "", /^(TABLE|PRE)$/);
  }
  assert.equal(box.querySelectorAll(".rv-card-wide .rv-card-wide").length, 0);
});
