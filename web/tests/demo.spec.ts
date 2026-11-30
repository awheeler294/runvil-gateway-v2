// The demo for showing the page (milestone 17.9): sketches/gateway-demo.html,
// opened straight from disk with no Gateway, runs the real page on made-up
// data. Its banner shows; every rail item opens its screen (Local, Remote,
// Profiles, Logs with its Requests tab, API, Settings and each of its
// sections, the ones not built yet labelled so); Model folders opens from
// Local; Try it sends and shows the demo's answer; the demo knew an answer
// for every call; and no request leaves the page (only the file itself is
// read; the fixtures' guard blocks and fails anything else).

import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

import { expect, test } from "./harness/fixtures.ts";

const DEMO = pathToFileURL(join(dirname(fileURLToPath(import.meta.url)), "..", "..", "sketches", "gateway-demo.html")).href;

const NOT_BUILT = "Not built yet — coming in a later sprint";

test("demo_17_9_the_demo_opens_from_disk_shows_every_screen_and_sends_nothing", async ({ page, network }) => {
  // The demo file itself is read from disk; nothing else may be asked for.
  network.allow("file://");
  const asked: string[] = [];
  page.on("request", (request) => asked.push(request.url()));
  const errors: string[] = [];
  page.on("pageerror", (error) => errors.push(error.message));
  page.on("console", (message) => {
    if (message.type() === "error") {
      errors.push(message.text());
    }
  });

  await page.goto(DEMO);
  await expect(page.locator("html")).toHaveAttribute("data-ready", "true");
  await expect(page.locator("#demo-banner")).toHaveText("Demo with Mock Data");
  await expect(page.locator(".rv-rail-label")).toHaveText(["Local", "Remote", "Profiles", "Logs", "API", "Settings"]);

  const screen = page.locator(".rv-screen");
  const visit = async (label: string, hash: string, shows: string): Promise<void> => {
    await page.locator(".rv-rail-item", { hasText: label }).click();
    await expect.poll(() => new URL(page.url()).hash).toBe(hash);
    await expect(screen).toContainText(shows);
  };
  await visit("Local", "#/local", "Qwen3-8B-GGUF");
  await visit("Remote", "#/remote", "openai/gpt-4o-mini");
  await visit("Profiles", "#/profiles", "coding");
  await visit("Logs", "#/logs", "gateway.log");
  await screen.getByText("Requests", { exact: false }).first().click();
  await expect(screen).toContainText("Write a haiku about a quiet server room.");
  await visit("API", "#/api", "Runvil Gateway API");
  await visit("Settings", "#/settings", "System");

  // Each Settings section: the built ones draw, the others say so.
  const sections = page.locator(".rv-set-item");
  await expect(sections).toHaveText(["System", "General", "Engines", "API Keys", "Security"]);
  for (const [label, key, built] of [
    ["System", "system", true],
    ["General", "general", false],
    ["Engines", "engines", true],
    ["API Keys", "api-keys", true],
    ["Security", "security", true],
  ] as const) {
    await sections.filter({ hasText: label }).click();
    await expect.poll(() => new URL(page.url()).hash).toBe(`#/settings/${key}`);
    if (built) {
      await expect(screen).not.toContainText(NOT_BUILT);
    } else {
      await expect(screen).toContainText(NOT_BUILT);
    }
  }
  await expect(screen).toContainText("Security");
  // API Keys (milestone 18.9, named Secrets until decision 624) shows the made-up rows, hints only.
  await sections.filter({ hasText: "API Keys" }).click();
  await expect(screen.locator(".rv-sec-name")).toHaveText(["openai", "mistral", "anthropic", "gemini", "groq", "deepseek", "openrouter", "Hugging Face token", "Web search key"]);
  await expect(screen).toContainText("From the environment variable HF_TOKEN_FOR_RUNVIL");
  // Security (milestone 18.10): the made-up websites and keys; the public address off, its switch live (19.1).
  await sections.filter({ hasText: "Security" }).click();
  await expect(screen.locator(".rv-secu-o")).toHaveText(["https://notes.example.com"]);
  await expect(screen.locator(".rv-secu-kname")).toHaveText(["Harness on the laptop", "Home dashboard"]);
  await expect(screen.locator(".rv-secu-switch")).toBeEnabled();

  // Model folders, opened from Local.
  await visit("Local", "#/local", "Qwen3-8B-GGUF");
  await screen.getByText("Model folders").first().click();
  await expect.poll(() => new URL(page.url()).hash).toBe("#/model-folders");
  await expect(screen).toContainText("C:\\Users\\demo\\Models");

  // Try it answers from the sample data.
  await visit("API", "#/api", "Runvil Gateway API");
  await screen.locator(".rv-api-filter").fill("list_models");
  const box = screen.locator('.rv-api-op[data-key="GET /v1/models"]');
  await box.locator(".rv-api-op-row").click();
  await box.locator(".rv-try-open").click();
  const tryIt = box.locator(".rv-try");
  await tryIt.locator(".rv-try-send").click();
  await expect(tryIt.locator(".rv-try-stat")).toHaveText("200 OK");
  await expect(tryIt.locator(".rv-try-body")).toContainText('"object": "list"');

  // The demo had an answer for every call, and the page logged no error.
  await expect(page.locator("#demo-unknown")).toHaveCount(0);
  expect(errors).toEqual([]);
  // Only the demo file itself was asked for (pictures are inline data).
  const page_ = DEMO.split("#")[0];
  const left = asked.filter((url) => !url.startsWith("data:") && !url.startsWith("blob:") && url.split("#")[0] !== page_);
  expect(left).toEqual([]);
});
