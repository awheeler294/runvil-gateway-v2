// The one browser test against the real Hugging Face (PLAN-MVP2.md,
// milestone 7.2): in a browser, Discover opens a small public repo through
// the Gateway, the version's size is checked before anything is fetched,
// and "↓ Download" downloads it, with the finished notice, "✓ Downloaded"
// and the model on the Local list (S-20.15, S-20.16, S-20.18, S-18.1).
//
// It is left out of every normal run and runs only, and alone, when the
// owner starts that one run with `node test.ts --owner-approved --real-hf`
// (tests/harness/switch.ts); a variable left in a window never counts.
// The Gateway reaches Hugging Face; Chrome still reaches only the Gateway
// (publishers' pictures are answered 404 here, as in discover.spec.ts).
// The download, about 429 MB, goes into the test's own temporary folder,
// which the fixture removes and checks gone afterwards; the test refuses to
// download more than 1 GB or with less than 5 GB free.

import { statSync } from "node:fs";
import { join } from "node:path";

import type { Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import type { TestGateway } from "./harness/gateway.ts";
import { inBrowser, system } from "./harness/open.ts";

/**
 * `bytes` as Discover's version table shows it (S-20.16): MiB below 1 GiB
 * (whole), else GiB (one decimal). Not the pills' format (`gib`, S-20.8);
 * the one real-download run of 2026-11-21 stopped on that mix-up.
 */
function versionSize(bytes: number): string {
  return bytes < 1024 ** 3 ? `${Math.round(bytes / 1024 ** 2)} MiB` : `${(bytes / 1024 ** 3).toFixed(1)} GiB`;
}

/** A small public GGUF repo, from the publisher of the real-model suite's model. */
const REPO = "ggml-org/Qwen3-0.6B-GGUF";

/** Its smallest version: one file of about 429 MB. */
const QUANT = "Q4_0";

/** The version's one file. */
const FILE = "Qwen3-0.6B-Q4_0.gguf";

/** The version as the Gateway names it. */
const SOURCE = `${REPO}:${QUANT}`;

/** The most this test may download: well under CLAUDE.md's 3 GB. */
const MOST_BYTES = 1e9;

/** The least free space a download may start with, in GB (CLAUDE.md). */
const LEAST_FREE_GB = 5;

/** The whole test's time limit: a slow network fails it, and the folder is still removed. */
const LIMIT_MS = 20 * 60_000;

type Json = Record<string, unknown>;

/** `GET path` from the Gateway with its key, from the test itself. */
async function get(gateway: TestGateway, path: string): Promise<Json> {
  const answer = await fetch(`${gateway.origin}${path}`, {
    headers: { authorization: `Bearer ${gateway.apiKey}` },
  });
  expect(answer.status, path).toBe(200);
  return (await answer.json()) as Json;
}

/** The version's row in the Gateway's version list. */
async function versionRow(gateway: TestGateway): Promise<Json> {
  const listed = await get(gateway, `/admin/hf/model/${REPO}/versions`);
  const versions = (listed["versions"] ?? []) as Json[];
  const row = versions.find((one) => one["quant"] === QUANT);
  expect(row, `${QUANT} in ${JSON.stringify(listed)}`).toBeDefined();
  return row ?? {};
}

test("s20_15_s20_16_s20_18_s18_1_a_small_real_download_from_hugging_face_lands_in_the_temporary_home_in_a_browser", async ({
  page,
  realHfGateway: gateway,
}) => {
  test.setTimeout(LIMIT_MS);
  await page.route("https://huggingface.co/api/avatars/**", (route: Route) =>
    route.fulfill({ status: 404, contentType: "application/json", body: "{}" }),
  );

  // Before anything is fetched: enough free space, and a small version not on disk.
  const disk = (await system(gateway))["disk"] as Json;
  expect(Number(disk["free_gb"]), "at least 5 GB free").toBeGreaterThanOrEqual(LEAST_FREE_GB);
  const before = await versionRow(gateway);
  expect(before["file"]).toBe(FILE);
  const bytes = Number(before["download_bytes"]);
  expect(bytes, "something to download").toBeGreaterThan(0);
  expect(bytes, "under 1 GB, well under the 3 GB limit").toBeLessThan(MOST_BYTES);
  expect(before["downloaded"]).toBe(false);
  expect(before["partly_downloaded"]).toBe(false);

  // Discover opens the pasted repo and shows the version with its size.
  const { root } = await inBrowser(page, gateway, "#/discover");
  await root.locator(".rv-disc-search input").fill(`https://huggingface.co/${REPO}`);
  await expect(root.locator(".rv-disc-title")).toHaveText(["Qwen3-0.6B-GGUF"], { timeout: 60_000 });
  const row = root
    .locator(".rv-q-row:not(.rv-q-head)")
    .filter({ has: root.locator(".rv-q-quant", { hasText: new RegExp(`^${QUANT}$`) }) });
  await expect(row).toHaveCount(1, { timeout: 60_000 });
  await expect(row.locator(".rv-q-size")).toHaveText(versionSize(Number(before["size_bytes"])));
  await expect(row.locator(".rv-q-download")).toHaveText("↓ Download");

  // "↓ Download" fetches it into the test's home, and says when it is done.
  await row.locator(".rv-q-download").click();
  await expect(root.locator(".rv-notice-text")).toContainText([`Download finished: ${SOURCE}`], { timeout: LIMIT_MS - 120_000 });
  await expect(row.locator(".rv-q-action")).toHaveText("✓ Downloaded");
  const after = await versionRow(gateway);
  expect(after["downloaded"]).toBe(true);
  const library = ((await get(gateway, "/admin/library"))["models"] ?? []) as Json[];
  expect(library.filter((model) => model["repo"] === SOURCE && model["downloaded"] === true)).toHaveLength(1);
  const file = join(gateway.root, "home", ".runvil", "gateway-v2", "models", ...REPO.split("/"), FILE);
  expect(statSync(file).size, "the whole file, inside the test's folder").toBe(bytes);

  // It is on the Local list.
  await root.locator(".rv-back").click();
  await expect(root.locator(".rv-local-title")).toContainText(["Qwen3-0.6B-GGUF"]);
});
