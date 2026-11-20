// The page as the owner's browser opens it (milestone 4.3): through the
// Settings URL, signed in with the cookie, under the browser protections,
// with no request to any other host (the fixtures' guard); and inside
// Workshop's panel under Workshop's own policy (C-8.1, C-8.3, S-3.2, S-3.3,
// S-3.13).

import { expect, test } from "./harness/fixtures.ts";

const POLICY =
  "default-src 'none'; script-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data: https:; " +
  "connect-src 'self'; frame-ancestors 'none'; base-uri 'none'; form-action 'none'";

test("s3_3_c8_3_s3_13_the_settings_url_opens_the_page_signed_in_and_protected", async ({
  page,
  context,
  gateway,
}) => {
  const answer = await page.goto(`${gateway.origin}/auth?key=${encodeURIComponent(gateway.apiKey)}`);
  // The page adds its screen's address (S-20.7); the key is gone.
  expect(page.url().split("#")[0], "the key does not stay in the address").toBe(`${gateway.origin}/config/`);
  expect(answer?.status()).toBe(200);
  const redirect = await answer?.request().redirectedFrom()?.response();
  expect(redirect?.status()).toBe(302);
  expect(redirect?.headers()["cache-control"]).toBe("no-store");

  const headers = answer?.headers() ?? {};
  expect(headers["content-security-policy"]).toBe(POLICY);
  expect(headers["x-frame-options"]).toBe("DENY");
  expect(headers["referrer-policy"]).toBe("no-referrer");
  expect(headers["cache-control"]).toBe("no-store");
  expect(headers["x-content-type-options"]).toBe("nosniff");
  expect(headers["permissions-policy"]).toBe("camera=(), microphone=(), geolocation=()");

  await expect(page).toHaveTitle("Runvil Gateway Config");
  await expect(page.locator("html")).toHaveAttribute("data-ready", "true");

  const cookies = await context.cookies(gateway.origin);
  expect(cookies.map((cookie) => cookie.name)).toEqual(["runvil-gateway-session"]);
  const [cookie] = cookies;
  expect(cookie?.httpOnly).toBe(true);
  expect(cookie?.sameSite).toBe("Lax");
  expect(cookie?.path).toBe("/");
  expect(cookie?.expires, "a session cookie, ended with the browser").toBe(-1);
  expect(cookie?.value).not.toContain(gateway.apiKey);
  expect(await page.evaluate(() => document.cookie), "script cannot read it").toBe("");

  // The page's own calls carry the cookie in place of the key.
  const status = await page.evaluate(async () => (await fetch("/admin/status")).status);
  expect(status).toBe(200);

  // The policy keeps inline script from running.
  const ran = await page.evaluate(() => {
    const script = document.createElement("script");
    script.textContent = "window.rvInline = true";
    document.head.append(script);
    return Reflect.get(window, "rvInline") === true;
  });
  expect(ran).toBe(false);
});

test("c8_1_s3_2_the_page_opens_without_signing_in_but_its_calls_need_the_cookie", async ({ page, gateway }) => {
  const answer = await page.goto(`${gateway.origin}/config/`);
  expect(answer?.status()).toBe(200);
  await expect(page.locator("html")).toHaveAttribute("data-ready", "true");
  const status = await page.evaluate(async () => (await fetch("/admin/status")).status);
  expect(status).toBe(401);
  const icon = await page.evaluate(async () => {
    const got = await fetch("icons/runvil-icon@2x.png");
    return [got.status, got.headers.get("content-type")];
  });
  expect(icon).toEqual([200, "image/png"]);
});

test("s3_13_the_page_works_in_workshops_panel_under_workshops_policy", async ({ page, standIn }) => {
  await page.goto(`${standIn.origin}/`);
  const frame = page.frameLocator("#panel");
  await expect(frame.locator("html")).toHaveAttribute("data-ready", "true");
  const inner = page.frames().find((one) => one.url().includes("/gateway/config/"));
  expect(await inner?.title()).toBe("Runvil Gateway Config");
});
