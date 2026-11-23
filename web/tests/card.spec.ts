// A repo's model card in Discover's details, in both modes (S-20.16,
// S-3.14, R-75): the "README" below the versions, its front matter removed,
// rendered from Markdown and cleaned before it is shown; a hostile card runs
// nothing (no script, no event handler, no `javascript:` or `data:`
// address, no frame, form, style or SVG survives); outside links open in a
// new tab without telling the site where they came from, anchors within the
// text stay links (D-113) that scroll to their heading inside the card,
// the page's address unchanged (OVERNIGHT-DECISIONS.md 161), and links to
// the page's
// own pages show as plain text; `https:` pictures load,
// others lose their address; wide tables and code scroll sideways with
// "Scroll sideways for more"; a repo without a card (404) or whose card
// failed shows no "README". The test answers the Gateway's routes itself,
// as a fake Hugging Face behind the Gateway would (directly in a browser,
// through the stand-in Workshop in the panel); card pictures come from a
// test host the test answers, as publishers' pictures do in
// discover.spec.ts.

import type { Frame, Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

const GB = 1e9;

const SYSTEM: Json = {
  cpu: { logical_cores: 16, physical_cores: 8 },
  ram: { total_bytes: 16 * GB, free_bytes: 12 * GB },
  disk: { path: "", total_gb: 999, free_gb: 60, percent_used: 9 },
  gpus: [{ index: 0, name: "Card", total_bytes: 9 * GB, free_bytes: 8 * GB }],
};

/** A one-pixel PNG, for the pictures that load. */
const PIXEL = Buffer.from("iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mNkYAAAAAYAAjCB0C8AAAAASUVORK5CYII=", "base64");

/** Sets `window.rvCardRan` when anything in the card runs. */
const RAN = "window.rvCardRan=1";

/** A card that keeps every allowed kind of formatting and tries every trick S-3.14 removes. */
const HOSTILE_CARD = [
  "---",
  "license: mit",
  "secret_front_matter: shown-never",
  "---",
  "# Model card",
  "",
  "Some *emphasis*, **strong** and `code`.",
  "",
  "- one",
  "- two",
  "",
  `[site](https://example.test/page) [bad](javascript:${RAN}) [data](data:text/html,<script>${RAN}</script>) [own](#usage) [admin](/admin/library)`,
  "",
  "![logo](https://pictures.test/logo.png) ![plain](http://pictures.test/plain.png) ![inline](data:image/png;base64,AAAA)",
  "",
  `<script>${RAN}</script>`,
  `<img src="https://pictures.test/missing.png" onerror="${RAN}">`,
  `<p onclick="${RAN}" style="position:fixed;inset:0" class="rv-q-download" id="app" data-x="1">raw paragraph</p>`,
  `<iframe src="https://example.test/frame"></iframe><object data="https://example.test/o"></object>`,
  `<form action="/shutdown" method="post"><button>Stop</button></form>`,
  "<style>.rv-disc-details { display: none }</style>",
  `<svg onload="${RAN}"><a href="javascript:${RAN}"><text>svg</text></a></svg>`,
  `<math><mtext><table><mglyph><style><img src=x onerror="${RAN}"></style></mglyph></table></mtext></math>`,
  "",
  "| A very long column heading number one | Another very long column heading two | And a third very long column heading | And a fourth one to be sure |",
  "|---|---|---|---|",
  "| value that is long enough to need room | value that is long enough to need room | value that is long enough to need room | value |",
  "",
  "```",
  "short",
  "```",
  "",
  // Room enough that the "Usage" heading the `#usage` link leads to is
  // further down the card.
  ...Array.from({ length: 40 }, (_, at) => `Filler line ${at + 1}.\n`),
  "## Usage",
  "",
  "How to use it.",
].join("\n");

/** The fake Gateway's state and the calls the page made. */
interface Fake {
  readonly cards: Map<string, { status: number; body: string }>;
  readonly pictures: string[];
  count(prefix: string): number;
}

async function fakeGateway(page: Page): Promise<Fake> {
  const calls: string[] = [];
  const fake: Fake = {
    cards: new Map(),
    pictures: [],
    count: (prefix) => calls.filter((call) => call.startsWith(prefix)).length,
  };
  await page.route("https://huggingface.co/api/avatars/**", (route: Route) => route.fulfill({ status: 404, contentType: "application/json", body: "{}" }));
  await page.route("**://pictures.test/**", async (route: Route) => {
    const url = route.request().url();
    fake.pictures.push(url);
    if (url.endsWith("/missing.png")) {
      await route.fulfill({ status: 404, body: "" });
    } else {
      await route.fulfill({ status: 200, contentType: "image/png", body: PIXEL });
    }
  });
  await page.route(
    (url) => /\/admin\/(system|library|hf\/|downloads)/.test(url.pathname),
    async (route: Route) => {
      const url = new URL(route.request().url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/")) + url.search;
      calls.push(`${route.request().method()} ${path}`);
      const json = (body: unknown) => route.fulfill({ status: 200, contentType: "application/json", body: JSON.stringify(body) });
      if (path.startsWith("/admin/system")) {
        await json(SYSTEM);
      } else if (path.startsWith("/admin/library")) {
        await json({ models: [] });
      } else if (path.startsWith("/admin/hf/search")) {
        await json([{ id: "Qwen/Qwen3-4B-GGUF" }, { id: "acme/Plain-GGUF" }, { id: "acme/Broken-GGUF" }]);
      } else if (path.endsWith("/readme")) {
        const repo = decodeURIComponent(path.slice("/admin/hf/model/".length, -"/readme".length));
        const card = fake.cards.get(repo) ?? { status: 404, body: "" };
        await route.fulfill({ status: card.status, contentType: card.status === 200 ? "text/markdown; charset=utf-8" : "application/json", body: card.body });
      } else if (path.endsWith("/versions")) {
        await json({ repo: "x", versions: [], vision: false, default_version: null, from_disk: false });
      } else if (path.startsWith("/admin/hf/model/")) {
        await json({ id: decodeURIComponent(path.slice("/admin/hf/model/".length)), tags: [] });
      } else {
        await json({ downloads: [] });
      }
    },
  );
  return fake;
}

/** Opens Discover: in a browser at its address, in the panel by "＋ Add a model" on Local. */
type Open = () => Promise<Opened>;

const rows = (root: Root) => root.locator(".rv-disc-row");

/** Whether anything in the card ran in the page's own frame. */
const ran = (frame: Frame): Promise<unknown> => frame.evaluate(() => Reflect.get(window, "rvCardRan"));

async function cardIsCleaned(page: Page, open: Open): Promise<void> {
  const fake = await fakeGateway(page);
  fake.cards.set("Qwen/Qwen3-4B-GGUF", { status: 200, body: HOSTILE_CARD });
  fake.cards.set("acme/Broken-GGUF", { status: 502, body: JSON.stringify({ error: { message: "no", code: "upstream_error" } }) });
  const opened = await open();
  const { root } = opened;
  const part = root.locator(".rv-card-part");
  const card = root.locator(".rv-card");
  await expect(part).toBeVisible();
  await expect(part.locator(".rv-card-title")).toHaveText("README");
  await expect.poll(() => fake.count("GET /admin/hf/model/Qwen/Qwen3-4B-GGUF/readme")).toBe(1);

  // Front matter removed; allowed formatting kept.
  await expect(card).not.toContainText("shown-never");
  await expect(card.locator("h1")).toHaveText("Model card");
  await expect(card.locator("em")).toHaveText("emphasis");
  await expect(card.locator("strong")).toHaveText("strong");
  await expect(card.locator("ul li")).toHaveText(["one", "two"]);
  await expect(card.locator("p", { hasText: "raw paragraph" })).toHaveCount(1);

  // Links: only http(s) and mailto outside the Gateway's own pages, each in
  // a new tab, no referrer, and anchors within the text, in the same tab
  // (D-113). Links to the page's own pages show as plain text
  // (OVERNIGHT-DECISIONS.md 69 b).
  await expect(card.locator("a[href]")).toHaveCount(2);
  await expect(card.locator("a[href]").first()).toHaveAttribute("href", "https://example.test/page");
  await expect(card.locator("a[href]", { hasText: /^own$/ })).toHaveAttribute("href", "#usage");
  await expect(card.locator("a:not([href])", { hasText: /^admin$/ })).toHaveCount(1);
  for (const link of await card.locator("a").all()) {
    if ((await link.getAttribute("href")) === "#usage") {
      await expect(link).not.toHaveAttribute("target", /./);
    } else {
      await expect(link).toHaveAttribute("target", "_blank");
    }
    await expect(link).toHaveAttribute("rel", "noopener noreferrer");
  }

  // Pictures: https only, without a referrer; the others lose their address.
  await expect(card.locator("img[src]")).toHaveCount(2);
  await expect(card.locator('img[src="https://pictures.test/logo.png"]')).toHaveAttribute("referrerpolicy", "no-referrer");
  await expect.poll(() => fake.pictures.some((url) => url.endsWith("/logo.png"))).toBe(true);
  await expect.poll(() => fake.pictures.some((url) => url.endsWith("/missing.png")), "the broken picture was asked, so its handler had its chance").toBe(true);
  expect(fake.pictures.some((url) => url.startsWith("http://")), "no http picture is asked").toBe(false);

  // Nothing that runs or reaches out survives.
  await expect(card.locator("script, style, iframe, object, embed, form, button, input, svg, math")).toHaveCount(0);
  await expect(card.locator("[onclick], [onerror], [onload], [style], [class]:not(.rv-card-wide):not(.rv-card-hint), [id], [data-x]")).toHaveCount(0);
  await expect(root.locator(".rv-disc-details")).toBeVisible();
  await page.waitForTimeout(300);
  expect(await ran(opened.frame()), "nothing in the card ran").toBeUndefined();
  // Chrome reports the page's policy once for each handler attribute parsed,
  // even in the inert document DOMPurify parses in, where nothing can run
  // (harness_chrome_reports_the_policy_for_handlers_parsed_in_an_inert_document,
  // run 7, 2026-11-21; OVERNIGHT-DECISIONS.md 70). The card has three
  // (`<img onerror>`, `<p onclick>`, `<svg onload>`), so at most those three
  // reports, and no other refusal (an inline script, a load) is allowed.
  const policy = opened.errors.filter((error) => /Content Security Policy|Refused to/i.test(error));
  const handlers = policy.filter((error) => error.startsWith("Executing inline event handler violates"));
  expect(policy.filter((error) => !handlers.includes(error)), "no inline script or load was refused").toEqual([]);
  expect(handlers.length, "only the card's three handler attributes, reported while parsed").toBeLessThanOrEqual(3);

  // The wide table scrolls sideways with the hint; the short code needs none.
  const wide = card.locator(".rv-card-wide");
  await expect(wide).toHaveCount(2);
  await expect(card.locator(".rv-card-hint")).toHaveCount(2);
  await expect(card.locator(".rv-card-hint").first()).toHaveText("Scroll sideways for more");
  await expect(card.locator(".rv-card-hint").first()).toBeVisible();
  await expect(card.locator(".rv-card-hint").nth(1)).toBeHidden();
  await expect(wide.first().locator("table")).toHaveCount(1);
  await expect(wide.nth(1).locator("pre")).toHaveCount(1);

  // An anchor scrolls to its heading inside the card, and the page's
  // address stays as it was (the owner's answer, OVERNIGHT-DECISIONS.md 161).
  const address = opened.frame().url();
  await card.locator("a[href]", { hasText: /^own$/ }).click();
  await expect(card.locator("h2", { hasText: "Usage" })).toBeInViewport();
  expect(opened.frame().url(), "the page's address is unchanged").toBe(address);
  await expect(root.locator(".rv-disc-details"), "still on Discover").toBeVisible();

  // No card (404), or a failed one: no "README" at all.
  await rows(root).nth(1).locator(".rv-disc-pick").click();
  await expect(root.locator(".rv-disc-d-title")).toHaveText("Plain-GGUF");
  await expect.poll(() => fake.count("GET /admin/hf/model/acme/Plain-GGUF/readme")).toBe(1);
  await expect(part).toBeHidden();
  await rows(root).nth(2).locator(".rv-disc-pick").click();
  await expect.poll(() => fake.count("GET /admin/hf/model/acme/Broken-GGUF/readme")).toBe(1);
  await expect(part).toBeHidden();
  await expect(root.locator(".rv-notice-text"), "a failed card is left out quietly").toHaveCount(0);

  // Back to the first repo: its card again, not asked again.
  await rows(root).first().locator(".rv-disc-pick").click();
  await expect(card.locator("h1")).toHaveText("Model card");
  expect(fake.count("GET /admin/hf/model/Qwen/Qwen3-4B-GGUF/readme")).toBe(1);
}

test("s20_16_s3_14_r75_a_model_card_is_shown_cleaned_with_the_sideways_hint_in_a_browser", async ({ page, gateway }) => {
  await cardIsCleaned(page, () => inBrowser(page, gateway, "#/discover"));
});

test("s20_16_s3_14_r75_a_model_card_is_shown_cleaned_with_the_sideways_hint_in_workshops_panel", async ({ page, standIn }) => {
  await cardIsCleaned(page, async () => {
    const opened = await inPanel(page, standIn);
    await opened.root.locator(".rv-local-add").click();
    return opened;
  });
});
