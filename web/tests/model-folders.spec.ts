// The Model folders screen in both modes (R-72; S-20.41, S-20.21, S-20.6,
// S-20.7, S-19.18; the owner's approved sketch sketches/model-folders-v2.html,
// decisions 512 item 4 and 523 to 530): "📁 Model folders" beside
// "＋ Add a model" on Local, the screen with "← Back" (Local lit), each
// folder with its status in words and its count, "For this run only" on a
// --scan-dir folder (no Remove, its switch greyed), the suggested chips;
// adding by typing and by a chip staging the whole settings with the
// revision (nothing but `local.scan_dirs` changed: saved keys "***", the
// reference and the hidden header as read), "Not applied yet", the orange
// bar and its Review, a 422 shown as its messages with the typed path
// kept, a 412 in S-20.21's words, "include subfolders", Remove, Apply, the
// list asked every 5 seconds, a slow folder's amber "Slow" (S-19.41, 16.48);
// Add and Enter with no form (Workshop's
// frame is sandboxed without forms); Browse… and its folder window (S-19.21
// to S-19.23, decisions 527 and 528): opening at the home folder, "← Up",
// "This PC" with the answer's places, going in, "Show hidden folders", a
// refusal and an unreadable answer shown inside the window, which stays
// where it was, Cancel, and "Use this folder" staging the folder. The
// test answers the settings and folder routes itself (directly in a
// browser, through the stand-in Workshop in the panel), so no real drive is
// ever looked at; the page's timers run on Playwright's clock.

import type { Page, Route } from "@playwright/test";

import { expect, test } from "./harness/fixtures.ts";
import { type Opened, type Root, inBrowser, inPanel } from "./harness/open.ts";

type Json = Record<string, unknown>;

/** Hostile markup in a folder's path (shown as text, S-20.29). */
const MARKUP = "C:\\<img src=x onerror=alert(1)>";

const LMSTUDIO = "C:\\Users\\me\\.lmstudio\\models";
const NEW = "J:\\New models";

/** Hostile markup in a subfolder's name (shown as text). */
const MARKUP_NAME = "<img src=y onerror=alert(2)>";

/** The folder window's places, and its folders: a 403 for D:\Private, an unreadable answer for D:\AI\models. */
const PLACES = ["C:\\Users\\me", "C:\\", "D:\\"];
const TREE: Record<string, { parent: string | null; entries: string[]; hidden?: string[] }> = {
  "C:\\Users\\me": { parent: "C:\\Users", entries: ["Models", MARKUP_NAME], hidden: [".cache"] },
  "C:\\Users": { parent: "C:\\", entries: ["me"] },
  "C:\\": { parent: null, entries: ["Users"] },
  "D:\\": { parent: null, entries: ["AI", "Private"] },
  "D:\\AI": { parent: "D:\\", entries: ["models"], hidden: [".old"] },
};

/** The settings around the folders: a saved key, a reference and a hidden header, kept as read. */
const AROUND: Json = {
  "config-version": 0,
  server: { api_key: "***", trust_loopback: true },
  hf: { token: "${HF_TOKEN_FOR_RUNVIL}" },
  endpoint: [{ id: "groq", protocol: "openai", base_url: "https://api.groq.com/openai/v1", api_key: "***", headers: { "X-Key": "***", "X-Ref": "${HEADER_KEY}" } }],
};

/** The faked routes, and the calls the page made to them. */
interface Fake {
  saved: unknown[];
  staged: unknown[] | null;
  revision: number;
  /** Each folder's status and model count once in effect (`ok` and 0 when not named). */
  readonly states: Record<string, [string, number]>;
  /** The next staging answers 412. */
  stale: boolean;
  readonly calls: string[];
  readonly puts: { search: string; config: Json }[];
  count(call: string): number;
}

function pathOf(entry: unknown): string {
  return typeof entry === "string" ? entry.trim() : String((entry as Json)["path"]).trim();
}

function report(fake: Fake): Json[] {
  const rows = fake.saved.map((entry) => {
    const path = pathOf(entry);
    const [status, models] = fake.states[path] ?? ["ok", 0];
    const subfolders = typeof entry === "object" && (entry as Json)["subfolders"] === true;
    return { path, subfolders, source: "file", status, models: Array.from({ length: models }, (_, n) => `${path}\\m${n}.gguf`) };
  });
  return [...rows, { path: MARKUP, subfolders: false, source: "command_line", status: "ok", models: ["x.gguf"] }];
}

async function fakeGateway(page: Page): Promise<Fake> {
  const fake: Fake = {
    saved: ["D:\\Models", { path: "E:\\Old models", subfolders: true }, "F:\\Locked", "G:\\Bad", "H:\\Half"],
    staged: null,
    revision: 1,
    states: { "D:\\Models": ["ok", 7], "E:\\Old models": ["missing", 0], "F:\\Locked": ["permission_denied", 0], "G:\\Bad": ["unreadable", 0], "H:\\Half": ["partial", 2], [NEW]: ["ok", 3] },
    stale: false,
    calls: [],
    puts: [],
    count: (call) => fake.calls.filter((one) => one === call).length,
  };
  const doc = (dirs: unknown[]): Json => ({ ...AROUND, local: { max_loaded_models: 2, scan_dirs: dirs } });
  await page.route(
    (url) => /\/admin\/(config|config-dirty|config-pending|config-apply|folders|folders\/suggested)$/.test(url.pathname),
    async (route: Route) => {
      const request = route.request();
      const url = new URL(request.url());
      const path = url.pathname.slice(url.pathname.indexOf("/admin/"));
      const call = `${request.method()} ${path}${url.search}`;
      fake.calls.push(call);
      const revision = `r${fake.revision}`;
      const json = (status: number, body: unknown) => route.fulfill({ status, contentType: "application/json", body: JSON.stringify(body) });
      if (call === "GET /admin/config") {
        await json(200, { config: doc(fake.saved), settings: { "local.scan_dirs": { value: fake.saved, source: "file", applies: "apply", folders: report(fake) } }, revision });
      } else if (call === "GET /admin/config-dirty") {
        await json(200, { dirty: fake.staged !== null, files: [], sections: [], revision });
      } else if (call === "GET /admin/config-pending") {
        const changes = fake.staged === null ? [] : [{ path: "local.scan_dirs", running: fake.saved, pending: fake.staged, applies: "apply" }];
        await json(200, { pending: fake.staged !== null, config: fake.staged === null ? null : doc(fake.staged), changes, restart_required: false, profile: { active_profile: null }, file_changed_since_staged: false, revision });
      } else if (call === "GET /admin/folders/suggested") {
        await json(200, { folders: [LMSTUDIO, "D:\\Models"] });
      } else if (request.method() === "GET" && path === "/admin/folders") {
        const asked = url.searchParams.get("path") ?? "";
        const where = asked === "" ? "C:\\Users\\me" : asked;
        const hidden = url.searchParams.get("show_hidden") === "1";
        const folder = TREE[where];
        if (where === "D:\\Private") {
          await json(403, { error: { message: "Credential or configuration directories are not browseable.", type: "authentication_error", code: "folder_not_browsable" } });
        } else if (folder === undefined) {
          await route.fulfill({ status: 200, contentType: "text/html", body: "<html>not JSON</html>" });
        } else {
          const names = [...folder.entries, ...(hidden ? (folder.hidden ?? []) : [])];
          const entries = names.map((name) => ({ name, has_models: false, hidden: name.startsWith(".") }));
          await json(200, { current: where, parent: folder.parent, entries, suggestions: PLACES, truncated: false, model_files_here: [] });
        }
      } else if (request.method() === "PUT" && path === "/admin/config") {
        const config = (JSON.parse(request.postData() ?? "{}") as { config: Json }).config;
        fake.puts.push({ search: url.search, config });
        const dirs = ((config["local"] as Json | undefined)?.["scan_dirs"] ?? []) as unknown[];
        if (fake.stale || url.search !== `?revision=${revision}`) {
          fake.stale = false;
          fake.revision += 1;
          const message = `The settings changed since you read them (now at revision r${fake.revision}): read them again and redo the change.`;
          await json(412, { error: { message, type: "invalid_request_error", code: "config_revision_stale", revision: `r${fake.revision}` } });
        } else if (dirs.some((entry) => pathOf(entry).includes("nowhere"))) {
          const folder = pathOf(dirs.find((entry) => pathOf(entry).includes("nowhere")));
          await json(422, {
            error: {
              message: "The configuration has 1 problem.",
              type: "invalid_request_error",
              code: "config_write_rejected",
              errors: [{ pointer: `/config/local/scan_dirs/${dirs.length - 1}`, message: `local.scan_dirs (${folder}): Path does not exist` }],
            },
          });
        } else {
          fake.staged = dirs;
          fake.revision += 1;
          await json(200, { staged: ["gateway.toml.next"], revision: `r${fake.revision}` });
        }
      } else if (call.startsWith("POST /admin/config-apply")) {
        fake.saved = fake.staged ?? fake.saved;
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

/** Opens Local: in a browser at its address, in the panel where it opens. */
type Open = () => Promise<Opened>;

const browserOpen = (page: Page, gateway: Parameters<typeof inBrowser>[1]): Open => () => inBrowser(page, gateway, "#/local");
const panelOpen = (page: Page, standIn: Parameters<typeof inPanel>[1]): Open => () => inPanel(page, standIn);

const rows = (root: Root) => root.locator(".rv-folders-row");
const redNotices = (root: Root) => root.locator(".rv-notice.rv-error .rv-notice-text");

/** The page's errors, without Chrome's own line for an answer the test made a 4xx. */
function pageErrors(opened: Opened): string[] {
  return opened.errors.filter((error) => !error.includes("Failed to load resource"));
}

/** Everything sent but the folders is exactly as read. */
function onlyFoldersChanged(config: Json): void {
  const { local, ...rest } = config;
  expect(rest).toEqual(AROUND);
  expect((local as Json)["max_loaded_models"]).toBe(2);
}

async function modelFolders(page: Page, open: Open): Promise<void> {
  await page.clock.install();
  const fake = await fakeGateway(page);
  const opened = await open();
  const { root } = opened;

  // Local's top row: "📁 Model folders" before "＋ Add a model".
  await expect(root.locator(".rv-local-controls > a")).toHaveText(["📁 Model folders", "＋ Add a model"]);
  await root.locator(".rv-local-folders").click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/model-folders");
  await expect(root.locator(".rv-screen-name")).toHaveText("Model folders");
  await expect(root.locator(".rv-rail-item.rv-active .rv-rail-label")).toHaveText("Local");
  await expect(root.locator(".rv-back")).toHaveAttribute("href", "#/local");

  // The card: each folder with its status in words and its count; --scan-dir last.
  await expect(root.locator(".rv-folders-title")).toHaveText("Model folders");
  await expect(root.locator(".rv-folders-note")).toHaveText("Folders the Gateway looks in for model files you already have. Nothing in them is moved or changed.");
  await expect(rows(root)).toHaveCount(6);
  await expect(rows(root).locator(".rv-folders-pill")).toHaveText(["OK", "Missing", "No permission", "Unreadable", "Partly read", "OK"]);
  await expect(rows(root).locator(".rv-folders-count")).toHaveText(["7 models", "0 models", "0 models", "0 models", "2 models", "1 model"]);
  await expect(rows(root).nth(5).locator(".rv-folders-run")).toHaveText("For this run only (--scan-dir)");
  await expect(rows(root).nth(5).locator(".rv-folders-path")).toContainText(MARKUP);
  await expect(rows(root).nth(5).locator(".rv-folders-remove")).toHaveCount(0);
  await expect(rows(root).nth(5).locator("input")).toBeDisabled();
  await expect(rows(root).locator(".rv-folders-remove")).toHaveCount(5);
  await expect(rows(root).nth(1).locator("input")).toBeChecked();
  await expect(rows(root).nth(0).locator("input")).not.toBeChecked();
  await expect(root.locator("img[src='x']")).toHaveCount(0);
  await expect(root.locator(".rv-folders-browse")).toHaveText("Browse…");
  // The chips leave out a folder already listed.
  await expect(root.locator(".rv-folders-chip")).toHaveText([`+ ${LMSTUDIO}`]);

  // Add by typing: the whole settings staged with the revision; "Not applied yet"; the bar.
  await root.locator(".rv-folders-input").fill(`  ${NEW} `);
  await root.locator(".rv-folders-addbtn").click();
  await expect(root.locator(".rv-cbar")).toBeVisible();
  expect(fake.puts.at(-1)?.search).toBe("?revision=r1");
  const typed = fake.puts.at(-1)?.config ?? {};
  onlyFoldersChanged(typed);
  expect((typed["local"] as Json)["scan_dirs"]).toEqual([...(fake.saved as unknown[]), NEW]);
  await expect(rows(root)).toHaveCount(7);
  await expect(rows(root).nth(5).locator(".rv-folders-path")).toHaveText(NEW);
  await expect(rows(root).nth(5).locator(".rv-folders-pill")).toHaveText("Not applied yet");
  await expect(rows(root).nth(5).locator(".rv-folders-count")).toHaveText("—");
  await expect(root.locator(".rv-folders-input")).toHaveValue("");

  // Add by a chip: built on what is staged; then "No suggestions."
  await root.locator(".rv-folders-chip").click();
  await expect(rows(root)).toHaveCount(8);
  expect(fake.puts.at(-1)?.search).toBe("?revision=r2");
  expect(((fake.puts.at(-1)?.config ?? {})["local"] as Json)["scan_dirs"]).toEqual([...(fake.saved as unknown[]), NEW, LMSTUDIO]);
  await expect(root.locator(".rv-folders-chip")).toHaveCount(0);
  await expect(root.locator(".rv-folders-none")).toHaveText("No suggestions.");

  // Review shows the change to local.scan_dirs.
  await root.locator(".rv-cbar-review").click();
  await expect(root.locator(".rv-review-row .rv-review-path")).toHaveText(["local.scan_dirs"]);
  await root.locator(".rv-cbar-review").click();

  // A refused folder: its messages as red notices, the typed path kept, nothing staged.
  await root.locator(".rv-folders-input").fill("K:\\nowhere");
  await root.locator(".rv-folders-addbtn").click();
  await expect(redNotices(root)).toHaveText(["The configuration has 1 problem.", "local.scan_dirs (K:\\nowhere): Path does not exist"]);
  await expect(root.locator(".rv-folders-input")).toHaveValue("K:\\nowhere");
  await expect(rows(root)).toHaveCount(8);
  // Closed one by one: each close removes its notice, so the next is always the first.
  while ((await root.locator(".rv-notice-close").count()) > 0) {
    await root.locator(".rv-notice-close").first().click();
  }

  // A 412: S-20.21's words, the typed path kept.
  fake.stale = true;
  await root.locator(".rv-folders-input").fill("L:\\Later");
  // Enter adds too, with no form (Workshop's frame never submits one).
  await root.locator(".rv-folders-input").press("Enter");
  await expect(redNotices(root)).toHaveText(["The settings changed since you opened this. Check your change and save again."]);
  await expect(root.locator(".rv-folders-input")).toHaveValue("L:\\Later");
  await expect(rows(root)).toHaveCount(8);
  await root.locator(".rv-notice-close").click();
  await root.locator(".rv-folders-input").fill("");

  // "include subfolders": written as { path, subfolders = true }; the status stays until Apply.
  await rows(root).nth(0).locator("input").check();
  await expect.poll(() => ((fake.puts.at(-1)?.config ?? {})["local"] as Json)["scan_dirs"]).toEqual([
    { path: "D:\\Models", subfolders: true },
    { path: "E:\\Old models", subfolders: true },
    "F:\\Locked",
    "G:\\Bad",
    "H:\\Half",
    NEW,
    LMSTUDIO,
  ]);
  await expect(rows(root).nth(0).locator("input")).toBeChecked();
  await expect(rows(root).nth(0).locator(".rv-folders-pill")).toHaveText("OK");

  // Remove: the folder leaves the list.
  await rows(root).nth(1).locator(".rv-folders-remove").click();
  await expect(rows(root)).toHaveCount(7);
  await expect(rows(root).locator(".rv-folders-path").first()).toHaveText("D:\\Models");
  await expect(rows(root).nth(1).locator(".rv-folders-path")).toHaveText("F:\\Locked");
  for (const put of fake.puts) {
    onlyFoldersChanged(put.config);
  }

  // Browse…: the folder window, at the home folder (an empty path).
  const win = root.locator("[role='dialog']");
  const entries = win.locator(".rv-folders-entry");
  const crumbs = win.locator(".rv-folders-crumbs");
  const message = win.locator(".rv-folders-message");
  const putsBefore = fake.puts.length;
  await root.locator(".rv-folders-browse").click();
  await expect(win.locator(".rv-folders-modal-title")).toHaveText("Choose a folder");
  await expect(crumbs).toHaveText("C:\\Users\\me");
  await expect(entries).toHaveText(["← Up", "📁 Models", `📁 ${MARKUP_NAME}`]);
  await expect(root.locator("img[src='y']")).toHaveCount(0);
  expect(fake.calls).toContain("GET /admin/folders?path=");
  // "← Up" to the top, then "This PC": the answer's places, "Use this folder" greyed.
  await entries.first().click();
  await expect(crumbs).toHaveText("C:\\Users");
  await entries.first().click();
  await expect(crumbs).toHaveText("C:\\");
  await entries.first().click();
  await expect(crumbs).toHaveText("This PC");
  await expect(entries).toHaveText(PLACES.map((place) => `📁 ${place}`));
  await expect(win.locator(".rv-folders-use")).toBeDisabled();
  // A place, then a refusal: its message inside the window, which stays where it was.
  await entries.nth(2).click();
  await expect(crumbs).toHaveText("D:\\");
  await expect(entries).toHaveText(["← Up", "📁 AI", "📁 Private"]);
  await entries.nth(2).click();
  await expect(message).toHaveText("Credential or configuration directories are not browseable.");
  await expect(crumbs).toHaveText("D:\\");
  await expect(redNotices(root)).toHaveCount(0);
  // Going in clears it; "Show hidden folders" asks again.
  await entries.nth(1).click();
  await expect(crumbs).toHaveText("D:\\AI");
  await expect(message).toBeHidden();
  await win.locator(".rv-folders-hidden input").check();
  await expect(entries).toHaveText(["← Up", "📁 models", "📁 .old"]);
  expect(fake.calls).toContain("GET /admin/folders?path=D%3A%5CAI&show_hidden=1");
  // An answer the page can't read: S-20.6's words inside the window, never behind it.
  await entries.nth(1).click();
  await expect(message).toHaveText("The Gateway sent an answer this page can't read (200).");
  await expect(crumbs).toHaveText("D:\\AI");
  await expect(win.locator(".rv-folders-hidden input")).toBeChecked();
  await expect(redNotices(root)).toHaveCount(0);
  // Cancel: the window closes, nothing staged.
  await win.locator(".rv-folders-cancel").click();
  await expect(win).toHaveCount(0);
  expect(fake.puts.length).toBe(putsBefore);
  // "Use this folder": staged as typing does; the window closes; "Not applied yet".
  await root.locator(".rv-folders-browse").click();
  await expect(crumbs).toHaveText("C:\\Users\\me");
  for (const where of ["C:\\Users", "C:\\", "This PC"]) {
    await entries.first().click();
    await expect(crumbs).toHaveText(where);
  }
  await entries.nth(2).click();
  await expect(crumbs).toHaveText("D:\\");
  await entries.nth(1).click();
  await expect(crumbs).toHaveText("D:\\AI");
  await win.locator(".rv-folders-use").click();
  await expect(win).toHaveCount(0);
  await expect(rows(root)).toHaveCount(8);
  await expect(rows(root).nth(6).locator(".rv-folders-path")).toHaveText("D:\\AI");
  await expect(rows(root).nth(6).locator(".rv-folders-pill")).toHaveText("Not applied yet");
  expect(((fake.puts.at(-1)?.config ?? {})["local"] as Json)["scan_dirs"]).toEqual([
    { path: "D:\\Models", subfolders: true },
    "F:\\Locked",
    "G:\\Bad",
    "H:\\Half",
    NEW,
    LMSTUDIO,
    "D:\\AI",
  ]);
  onlyFoldersChanged(fake.puts.at(-1)?.config ?? {});

  // Apply: the new folder in effect, with its status and count.
  await root.locator(".rv-cbar-apply").click();
  await expect(root.locator(".rv-notice.rv-success .rv-notice-text")).toHaveText("Settings applied");
  await expect(root.locator(".rv-cbar")).toBeHidden();
  await expect(rows(root).nth(4).locator(".rv-folders-path")).toHaveText(NEW);
  await expect(rows(root).nth(4).locator(".rv-folders-pill")).toHaveText("OK");
  await expect(rows(root).nth(4).locator(".rv-folders-count")).toHaveText("3 models");

  // The list is asked again every 5 seconds while showing: a drive unplugged turns Missing.
  fake.states["D:\\Models"] = ["missing", 0];
  const asked = fake.count("GET /admin/config");
  await page.clock.runFor(5_000);
  await expect.poll(() => fake.count("GET /admin/config")).toBeGreaterThan(asked);
  await expect(rows(root).nth(0).locator(".rv-folders-pill")).toHaveText("Missing");

  // S-19.41: a folder not looked at within 5 seconds reads "Slow" in amber, its models still counted (16.48, decision 529).
  fake.states["F:\\Locked"] = ["slow", 4];
  const before = fake.count("GET /admin/config");
  await page.clock.runFor(5_000);
  await expect.poll(() => fake.count("GET /admin/config")).toBeGreaterThan(before);
  await expect(rows(root).nth(1).locator(".rv-folders-pill")).toHaveText("Slow");
  await expect(rows(root).nth(1).locator(".rv-folders-pill")).toHaveClass(/rv-tone-warn/);
  await expect(rows(root).nth(1).locator(".rv-folders-count")).toHaveText("4 models");

  // "← Back" returns to Local.
  await root.locator(".rv-back").click();
  await expect.poll(() => new URL(opened.frame().url()).hash).toBe("#/local");
  await expect(root.locator(".rv-screen-name")).toHaveText("Local");

  // Only these calls to the faked routes; nothing kept in the browser.
  const allowed = /^(GET \/admin\/(config|config-dirty|config-pending|folders\/suggested)|GET \/admin\/folders\?path=[^&]*(&show_hidden=1)?|PUT \/admin\/config\?revision=r\d+|POST \/admin\/config-apply\?revision=r\d+)$/;
  expect(fake.calls.every((call) => allowed.test(call)), fake.calls.join("\n")).toBe(true);
  expect(await opened.frame().evaluate(() => [localStorage.length, sessionStorage.length])).toEqual([0, 0]);
  expect(pageErrors(opened)).toEqual([]);
}

test("s20_41_s20_21_the_model_folders_screen_stages_each_change_in_a_browser", async ({ page, gateway }) => {
  await modelFolders(page, browserOpen(page, gateway));
});

test("s20_41_s20_21_the_model_folders_screen_stages_each_change_in_workshops_panel", async ({ page, standIn }) => {
  await modelFolders(page, panelOpen(page, standIn));
});
