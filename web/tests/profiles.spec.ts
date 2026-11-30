// The Profiles screen in both modes (R-72; S-20.22, S-20.21, S-20.6,
// S-20.7, C-7.1 to C-7.3; the owner's approved sketch sketches/profiles.html,
// decision 538; PLAN-PROFILES.md, milestone 17.8): its own rail item
// between Remote and Logs, the heading once with its note right under it,
// a card per profile with "Active", its models by name and no count,
// Activate switching the next start with the restart notice (and taking it
// away again on the running profile), "＋ New profile" with the name checks
// and the tick list in order, Save staging the whole settings with the
// revision (nothing but `profile` changed), a staged profile with Activate
// greyed, a 412 in S-20.21's words with the panel kept, a 422's message,
// a rename shown with "was", Remove asking first, Apply, and the warning
// for renaming the profile the Gateway starts with. Speech models (S-23.3;
// the approved sketch sketches/profiles-speech.html, decision 626): the
// "speech" tag, the tick list's speech part with the roles, and the tick
// rule's lines (old bug runvil-gateway#29). The test answers the
// profile and settings routes itself (directly in a browser, through the
// stand-in Workshop in the panel); the page's timers run on Playwright's
// clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;
type Profile = { name: string; models: string[] };

/** Hostile markup in a model's name (shown as text, S-20.29). */
const MARKUP = "<img src=x onerror=alert(1)>";

/** The settings around the profiles: a saved key, a reference and the local models, kept as read. */
const AROUND: Json = {
  "config-version": 0,
  server: { api_key: "***", trust_loopback: true },
  hf: { token: "${HF_TOKEN_FOR_RUNVIL}" },
  local_model: [
    { name: "qwen4", source: "Qwen/Qwen3-4B-GGUF:Q4_K_M" },
    { name: "qwen8", source: "Qwen/Qwen3-8B-GGUF:Q4_K_M" },
    { name: "coder", source: "acme/Coder-GGUF:Q4_K_M" },
    { name: MARKUP, source: "x/y:Q4_K_M" },
  ],
};

interface Fake {
  live: Profile[];
  staged: Profile[] | null;
  running: string | null;
  saved: string | null;
  revision: number;
  stale: boolean;
  readonly calls: string[];
  readonly puts: { search: string; config: Json }[];
  readonly switches: string[];
}

async function fakeGateway(page: Page, around: Json = AROUND, live?: Profile[]): Promise<Fake> {
  const fake: Fake = {
    live: live ?? [
      { name: "default", models: ["qwen8", "qwen4"] },
      { name: "coding", models: ["coder", MARKUP] },
      { name: "light", models: [] },
    ],
    staged: null,
    running: "default",
    saved: "default",
    revision: 1,
    stale: false,
    calls: [],
    puts: [],
    switches: [],
  };
  const doc = (profiles: Profile[]): Json => ({ ...around, profile: profiles });
  await page.route(
    (url) => /\/admin\/(profiles|status|switch-profile|config|config-dirty|config-pending|config-apply)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      const call = `${request.method()} ${path}${url.search}`;
      fake.calls.push(call);
      const revision = `r${fake.revision}`;
      const json = (status: number, body: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      if (call === "GET /admin/profiles") {
        await json(200, { profiles: fake.live.map((one) => one.name) });
      } else if (call === "GET /admin/status") {
        await json(200, { profile: fake.running, loaded_models: [] });
      } else if (call === "GET /admin/config") {
        await json(200, { config: doc(fake.live), settings: {}, revision });
      } else if (call === "GET /admin/config-dirty") {
        await json(200, { dirty: fake.staged !== null, files: [], sections: [], revision });
      } else if (call === "GET /admin/config-pending") {
        const changes = fake.staged === null ? [] : [{ path: "profile", running: fake.live, pending: fake.staged, applies: "apply" }];
        const config = fake.staged === null ? null : doc(fake.staged);
        await json(200, { pending: fake.staged !== null, config, changes, restart_required: false, profile: { active_profile: fake.saved }, file_changed_since_staged: false, revision });
      } else if (call === "POST /admin/switch-profile") {
        const name = (JSON.parse(request.postData() ?? "{}") as { name: string }).name;
        fake.switches.push(request.postData() ?? "");
        if (fake.live.some((one) => one.name === name)) {
          fake.saved = name;
          await json(200, { profile: name, restart_required: name !== fake.running });
        } else {
          await json(404, { error: { message: `profile "${name}" is not defined`, type: "invalid_request_error", code: "profile_not_found" } });
        }
      } else if (request.method() === "PUT" && path === "/admin/config") {
        const config = (JSON.parse(request.postData() ?? "{}") as { config: Json }).config;
        fake.puts.push({ search: url.search, config });
        const profiles = (config["profile"] ?? []) as Profile[];
        if (fake.stale || url.search !== `?revision=${revision}`) {
          fake.stale = false;
          fake.revision += 1;
          await json(412, { error: { message: "The settings changed since you read them.", type: "invalid_request_error", code: "config_revision_stale", revision: `r${fake.revision}` } });
        } else if (profiles.some((one) => one.name === "rejected")) {
          await json(422, {
            error: {
              message: "The configuration has 1 problem.",
              type: "invalid_request_error",
              code: "config_write_rejected",
              errors: [{ pointer: "/config/profile/3/name", message: 'profile "rejected": refused by the test' }],
            },
          });
        } else {
          fake.staged = profiles;
          fake.revision += 1;
          await json(200, { staged: ["gateway.toml.next"], revision: `r${fake.revision}` });
        }
      } else if (call.startsWith("POST /admin/config-apply")) {
        fake.live = fake.staged ?? fake.live;
        fake.staged = null;
        fake.revision += 1;
        await json(200, { applied: true, reloaded: true, restart_required: false, revision: `r${fake.revision}` });
      } else {
        await json(404, { error: { message: "not faked", type: "invalid_request_error", code: "not_found" } });
      }
    },
  );
  return fake;
}

type Open = () => Promise<Opened>;

const cards = (root: Root) => root.locator(".rv-profiles-card");
const card = (root: Root, name: string) => root.locator(`.rv-profiles-card[data-profile="${name}"]`);
const redNotices = (root: Root) => root.locator(".rv-notice.rv-error .rv-notice-text");
const restartNotice = (root: Root) => root.locator(".rv-notice.rv-restart");

/** The page's errors, without Chrome's own line for an answer the test made a 4xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

/** Everything sent but the profiles is exactly as read. */
function onlyProfilesChanged(config: Json, around: Json = AROUND): Profile[] {
  const { profile, ...rest } = config;
  expect(rest).toEqual(around);
  return profile as Profile[];
}

async function profilesScreen(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const opened = await open();
  const { root } = opened;

  // The rail: Profiles between Remote and Logs, with the sketch's mark (decisions 533 and 538).
  const items = root.locator(".rv-rail-item");
  await expect(items.locator(".rv-rail-label")).toHaveText(["Local", "Remote", "Profiles", "Logs", "API", "Settings"]);
  await expect(items.nth(2)).toHaveAttribute("href", "#/profiles");
  await expect(items.nth(2).locator(".rv-rail-icon")).toHaveText("☺");
  await items.nth(2).click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/profiles");
  await expect(root.locator(".rv-screen-name")).toHaveText("Profiles");
  await expect(root.locator(".rv-rail-item.rv-active .rv-rail-label")).toHaveText("Profiles");

  // The old bug https://github.com/cppalliance/runvil-gateway/issues/27 (S-20.22): the heading once, the note right under it.
  const screen = root.locator(".rv-profiles-screen");
  await expect(screen.locator("h1, h2")).toHaveText(["Profiles"]);
  await expect(root.locator(".rv-profiles-note")).toHaveText(
    "A profile is the set of models loaded when the Gateway starts. Models can still be loaded and unloaded while it runs.",
  );
  const gap = await screen.evaluate((own) => {
    const heading = own.querySelector("h1")?.getBoundingClientRect();
    const note = own.querySelector(".rv-profiles-note")?.getBoundingClientRect();
    return heading === undefined || note === undefined ? 999 : note.top - heading.bottom;
  });
  expect(gap).toBeLessThan(24);

  // The cards (C-7.1, C-7.2): Active on the running one; each model by name with "local".
  await expect(cards(root).locator(".rv-profiles-nm")).toHaveText(["default", "coding", "light"]);
  await expect(card(root, "default").locator(".rv-profiles-active")).toHaveText("Active");
  await expect(card(root, "default").locator(".rv-profiles-activate")).toHaveCount(0);
  await expect(card(root, "default").locator(".rv-profiles-pm-name")).toHaveText(["qwen8", "qwen4"]);
  await expect(card(root, "default").locator(".rv-profiles-pm-tag")).toHaveText(["local", "local"]);
  await expect(card(root, "coding").locator(".rv-profiles-pm-name")).toHaveText(["coder", MARKUP]);
  await expect(root.locator("img[src='x']")).toHaveCount(0);
  await expect(card(root, "light").locator(".rv-profiles-nomodels")).toHaveText("No models: nothing loads when the Gateway starts with this profile.");
  // The old bug https://github.com/cppalliance/runvil-gateway/issues/28 (S-20.22): no model count anywhere.
  await expect(screen).not.toContainText(/\d+ models?\b/);

  // Activate (C-7.3, S-10.26): the next start's profile, with the restart notice; nothing loads now.
  await card(root, "coding").locator(".rv-profiles-activate").click();
  await expect.poll(() => fake.switches).toEqual(['{"name":"coding"}']);
  await expect(restartNotice(root)).toHaveText("Restart the Gateway to start profile coding.");
  await expect(card(root, "coding").locator(".rv-profiles-next")).toHaveText("Starts next time");
  await expect(card(root, "coding").locator(".rv-profiles-activate")).toHaveCount(0);
  await expect(card(root, "default").locator(".rv-profiles-active")).toHaveText("Active");
  await card(root, "default").locator(".rv-profiles-activate").click();
  await expect(restartNotice(root)).toHaveCount(0);
  await expect(root.locator(".rv-profiles-next")).toHaveCount(0);

  // ＋ New profile: the name checked in the page, then ticks in order.
  await root.locator(".rv-profiles-new").click();
  const panel = root.locator(".rv-profiles-panel");
  await expect(panel.locator(".rv-profiles-panel-title")).toHaveText("New profile");
  await expect(panel.locator(".rv-profiles-tick-name")).toHaveCount(4);
  // No speech models in the settings: the speech part and its sentence are not drawn (decision 626).
  await expect(panel.locator(".rv-profiles-sgroup")).toHaveCount(0);
  await expect(panel.locator(".rv-profiles-ticknote")).toHaveText("Online models can't be in a profile: they need no loading.");
  await panel.locator(".rv-profiles-save").click();
  await expect(panel.locator(".rv-profiles-error")).toHaveText("Give the profile a name.");
  await panel.locator(".rv-profiles-name-box").fill("my/profile");
  await panel.locator(".rv-profiles-save").click();
  await expect(panel.locator(".rv-profiles-error")).toHaveText("The name can't hold / or \\.");
  expect(fake.puts).toEqual([]);
  await panel.locator(".rv-profiles-name-box").fill("writing");
  await panel.locator(".rv-profiles-tick").nth(2).locator("input").check();
  await panel.locator(".rv-profiles-tick").nth(1).locator("input").check();
  await expect(panel.locator(".rv-profiles-tick-order")).toHaveText(["", "2.", "1.", ""]);
  await panel.locator(".rv-profiles-name-box").press("Enter");
  await expect.poll(() => fake.puts.length).toBe(1);
  expect(fake.puts[0]?.search).toBe("?revision=r1");
  expect(onlyProfilesChanged(fake.puts[0]?.config ?? {})).toEqual([...fake.live, { name: "writing", models: ["coder", "qwen8"] }]);
  await expect(panel).toHaveCount(0);

  // The old bug https://github.com/cppalliance/runvil-gateway/issues/30 (S-20.22, decision 538): Activate greyed until Apply.
  await expect(card(root, "writing").locator(".rv-profiles-wait")).toHaveText("New, not applied yet");
  await expect(card(root, "writing").locator(".rv-profiles-activate")).toBeDisabled();
  await expect(card(root, "writing").locator(".rv-profiles-hint")).toHaveText(
    "Apply first: the Gateway and Workshop don't know this profile yet, so it can't be activated.",
  );
  await expect(root.locator(".rv-cbar-apply")).toBeVisible();

  // A 412: S-20.21's words, the panel kept as typed; saved again, a rename shown with "was".
  await card(root, "coding").locator(".rv-profiles-edit").click();
  await expect(panel.locator(".rv-profiles-panel-title")).toHaveText('Edit "coding"');
  await panel.locator(".rv-profiles-name-box").fill("code");
  fake.stale = true;
  await panel.locator(".rv-profiles-save").click();
  await expect(redNotices(root)).toContainText(["The settings changed since you opened this. Check your change and save again."]);
  await expect(panel.locator(".rv-profiles-name-box")).toHaveValue("code");
  await panel.locator(".rv-profiles-save").click();
  await expect(panel).toHaveCount(0);
  expect(onlyProfilesChanged(fake.puts.at(-1)?.config ?? {}).map((one) => one.name)).toEqual(["default", "code", "light", "writing"]);
  await expect(card(root, "code").locator(".rv-profiles-wait")).toHaveText("Renamed, not applied yet");
  await expect(card(root, "code").locator(".rv-profiles-was")).toHaveText("was coding");

  // A 422: its message and its problem as red notices; the panel stays.
  await root.locator(".rv-profiles-new").click();
  await panel.locator(".rv-profiles-name-box").fill("rejected");
  await panel.locator(".rv-profiles-save").click();
  await expect(redNotices(root)).toContainText(["The configuration has 1 problem.", 'profile "rejected": refused by the test']);
  await expect(panel).toHaveCount(1);
  await panel.locator(".rv-profiles-cancel").click();
  await expect(panel).toHaveCount(0);

  // Remove asks first, inside Edit (decision 538); Cancel removes nothing.
  const puts = fake.puts.length;
  await card(root, "light").locator(".rv-profiles-edit").click();
  await panel.locator(".rv-profiles-remove").click();
  await expect(panel.locator(".rv-profiles-question")).toHaveText('Remove the profile "light"? It waits in the orange bar until you apply.');
  await panel.locator(".rv-profiles-remove-no").click();
  await expect(panel.locator(".rv-profiles-confirm")).toBeHidden();
  expect(fake.puts.length).toBe(puts);
  await panel.locator(".rv-profiles-remove").click();
  await panel.locator(".rv-profiles-remove-yes").click();
  await expect(panel).toHaveCount(0);
  expect(onlyProfilesChanged(fake.puts.at(-1)?.config ?? {}).map((one) => one.name)).toEqual(["default", "code", "writing"]);
  await expect(card(root, "light").locator(".rv-profiles-wait")).toHaveText("Removed when you apply");
  await expect(card(root, "light").locator(".rv-profiles-edit")).toHaveCount(0);

  // Apply: the staged profiles in effect, and Activate on the new one.
  await root.locator(".rv-cbar-apply").click();
  await expect(cards(root).locator(".rv-profiles-nm")).toHaveText(["default", "code", "writing"]);
  await expect(root.locator(".rv-profiles-wait")).toHaveCount(0);
  await expect(card(root, "writing").locator(".rv-profiles-activate")).toBeEnabled();

  // Renaming the profile the Gateway starts with only warns (decision 538).
  await card(root, "default").locator(".rv-profiles-edit").click();
  await panel.locator(".rv-profiles-name-box").fill("everyday");
  await expect(panel.locator(".rv-profiles-warn")).toHaveText(
    'This is the profile the Gateway starts with. After you apply the new name, the next start finds no profile called "default" and starts with no profile, unless you activate "everyday" after applying.',
  );
  await panel.locator(".rv-profiles-cancel").click();

  // Asked again every 5 seconds while showing: a profile added elsewhere appears.
  fake.live = [...fake.live, { name: "later", models: [] }];
  await page.clock.runFor(5_000);
  await expect(cards(root).locator(".rv-profiles-nm")).toHaveText(["default", "code", "writing", "later"]);

  // Only these calls to the faked routes; nothing kept in the browser.
  const allowed =
    /^(GET \/admin\/(profiles|status|config|config-dirty|config-pending)|POST \/admin\/switch-profile|PUT \/admin\/config\?revision=r\d+|POST \/admin\/config-apply\?revision=r\d+)$/;
  expect(fake.calls.every((call) => allowed.test(call)), fake.calls.join("\n")).toBe(true);
  expect(await opened.frame().evaluate(() => [localStorage.length, sessionStorage.length])).toEqual([0, 0]);
  expect(pageErrors(opened)).toEqual([]);
}

/** The settings with the spec's recommended speech pair and a second fast one (S-23.3). */
const WITH_SPEECH: Json = {
  ...AROUND,
  stt_model: [
    { name: "whisper-base-en", role: "interim", source: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-base.en.bin" },
    { name: "whisper-tiny-en", role: "interim", source: "D:\\Models\\ggml-tiny.en.bin" },
    { name: "whisper-small-en", role: "final", source: "https://huggingface.co/ggerganov/whisper.cpp/resolve/main/ggml-small.en.bin" },
  ],
};

async function speechModels(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page, WITH_SPEECH, [
    { name: "default", models: ["qwen8", "whisper-base-en", "whisper-small-en"] },
    { name: "light", models: ["qwen4", "whisper-base-en"] },
  ]);
  const opened = await open();
  const { root } = opened;
  await root.locator(".rv-rail-item", { hasText: "Profiles" }).click();

  // On a card: "speech" where a local model says "local" (S-20.22; decision 626: plain "speech").
  await expect(card(root, "default").locator(".rv-profiles-pm-name")).toHaveText(["qwen8", "whisper-base-en", "whisper-small-en"]);
  await expect(card(root, "default").locator(".rv-profiles-pm-tag")).toHaveText(["local", "speech", "speech"]);

  // The tick list: the speech models under the local ones, each with its role, no order number.
  await card(root, "default").locator(".rv-profiles-edit").click();
  const panel = root.locator(".rv-profiles-panel");
  const speech = panel.locator(".rv-profiles-speech-tick");
  const box = (name: string) => speech.filter({ hasText: name }).locator("input");
  const hint = panel.locator(".rv-profiles-speech-hint");
  await expect(panel.locator(".rv-profiles-tgroup")).toContainText("Speech models, for dictation");
  await expect(panel.locator(".rv-profiles-tgroup-note")).toHaveText(
    "At most one fast and one accurate one. An accurate one needs a fast one; a fast one alone does both jobs. The small grey word is the role's name in the settings file.",
  );
  await expect(speech.locator(".rv-profiles-tick-name")).toHaveText([/^whisper-base-en/, /^whisper-tiny-en/, /^whisper-small-en/]);
  // The owner's decision 626: the roles in plain words, the file's word small beside.
  await expect(speech.locator(".rv-profiles-role")).toHaveText([
    "Fast: types while you speakinterim",
    "Fast: types while you speakinterim",
    "Accurate: corrects afterwardsfinal",
  ]);
  await expect(speech.locator(".rv-profiles-role-word")).toHaveText(["interim", "interim", "final"]);
  await expect(panel.locator(".rv-profiles-tick-order")).toHaveText(["", "1.", "", ""]);
  await expect(panel.locator(".rv-profiles-ticknote")).toHaveText(
    "Online models can't be in a profile: they need no loading. Changes to speech models take effect the next time the Gateway starts.",
  );
  await expect(hint).toBeHidden();

  // The old bug https://github.com/cppalliance/runvil-gateway/issues/29: unticking the fast one is not taken; the hint names the one to untick first.
  await box("whisper-base-en").click();
  await expect(box("whisper-base-en")).toBeChecked();
  await expect(hint).toHaveText(
    "Untick whisper-small-en first. It is the accurate one, and a profile can't have an accurate speech model without a fast one. To change the fast one instead, just tick the other fast one.",
  );
  await expect(speech.filter({ hasText: "whisper-small-en" })).toHaveClass(/rv-first/);

  // A second fast one takes the first one's place, with a line saying so (decision 626).
  await box("whisper-tiny-en").click();
  await expect(box("whisper-tiny-en")).toBeChecked();
  await expect(box("whisper-base-en")).not.toBeChecked();
  await expect(hint).toHaveText("A profile has only one fast speech model, so whisper-tiny-en takes the place of whisper-base-en.");

  // The accurate one, then the fast one: both go; a fast one alone does both jobs.
  await box("whisper-small-en").click();
  await expect(box("whisper-small-en")).not.toBeChecked();
  await expect(speech.filter({ hasText: "whisper-tiny-en" }).locator(".rv-profiles-role")).toHaveText(
    "Fast: types while you speak, and corrects afterwards toointerim",
  );
  await box("whisper-tiny-en").click();
  await expect(box("whisper-tiny-en")).not.toBeChecked();
  await expect(speech.filter({ hasText: "whisper-small-en" })).toHaveClass(/rv-dim/);

  // An accurate one with no fast one ticks nothing and says why (decision 626).
  await box("whisper-small-en").click();
  await expect(box("whisper-small-en")).not.toBeChecked();
  await expect(hint).toHaveText(
    "Tick a fast speech model first. whisper-small-en is an accurate one: it only corrects what a fast one has typed, so a profile can't have it on its own.",
  );

  // A local tick takes the line away; Save stages the list, nothing else changed.
  await panel.locator(".rv-profiles-tick").filter({ hasText: "qwen4" }).locator("input").check();
  await expect(hint).toBeHidden();
  await box("whisper-tiny-en").check();
  await box("whisper-small-en").check();
  await panel.locator(".rv-profiles-save").click();
  await expect(panel).toHaveCount(0);
  expect(onlyProfilesChanged(fake.puts.at(-1)?.config ?? {}, WITH_SPEECH)).toEqual([
    { name: "default", models: ["qwen8", "qwen4", "whisper-tiny-en", "whisper-small-en"] },
    { name: "light", models: ["qwen4", "whisper-base-en"] },
  ]);
  await expect(card(root, "default").locator(".rv-profiles-wait")).toHaveText("Changed, not applied yet");
  await expect(card(root, "default").locator(".rv-profiles-pm-tag")).toHaveText(["local", "local", "speech", "speech"]);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_22_s23_3_speech_models_tag_ticks_and_hints_in_a_browser", async ({ page, gateway }) => {
  await speechModels(page, () => inBrowser(page, gateway, "#/local"));
});

test("s20_22_s23_3_speech_models_tag_ticks_and_hints_in_workshops_panel", async ({ page, standIn }) => {
  await speechModels(page, () => inPanel(page, standIn));
});

test("s20_22_s20_21_c7_3_the_profiles_screen_lists_switches_and_stages_in_a_browser", async ({ page, gateway }) => {
  await profilesScreen(page, () => inBrowser(page, gateway, "#/local"));
});

test("s20_22_s20_21_c7_3_the_profiles_screen_lists_switches_and_stages_in_workshops_panel", async ({ page, standIn }) => {
  await profilesScreen(page, () => inPanel(page, standIn));
});
