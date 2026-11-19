# Plan: MVP 2, the Local page (stage 2)

**Draft for the owner's approval, 2026-11-19.** Nothing here is built yet. Rules for every session are in [CLAUDE.md](CLAUDE.md); MVP 1's plan and results are in [PLAN.md](PLAN.md). Written from the spec at `C:\Users\cleanroom\Documents\gateway-spec` (the same checkout MVP 1 used) and the owner's design mock (gist `f5716694…`, revision `a1793bd`, 2026-09-18).

## Summary

MVP 2 adds one web page to the Gateway: **Local**. On it you can:

- see the models on this computer, and which one is loaded;
- search Hugging Face for models, read a model's description, and download one, with a progress bar and a cancel button;
- load and unload models. The loaded model is the one Workshop's model picker offers.

The page opens in two places:

- **In a browser:** double-click `runvil-gateway.exe` while the Gateway is running, and the page opens signed in.
- **In Workshop:** Workshop's Gateway panel shows the same page, starting on Local.

It is built in four sprints (numbered after MVP 1's four):

| Sprint | Name | What you can try at the end |
|---|---|---|
| 4 | The empty page | The page opens in a browser and in Workshop's panel, with the title bar, the left menu and your computer's memory and disk shown |
| 5 | Your models | Qwen3-4B is listed; unloading it removes it from Workshop's picker, loading it brings it back |
| 6 | Find and download | Search Hugging Face, download a small model with progress, cancel and resume, load it, chat with it in Workshop |
| 7 | Finish | Remove from disk (if you say yes, question 2), a full test with real downloads, a review, and your final try |

**What the page follows.** Your mock gives the look: dark colours, orange accent, title bar, narrow left menu, list on the left, details on the right. The spec gives the behaviour and the safety rules. Where they differ, the spec wins, because R-70 says the mock is "adjusted only as SPEC section 20 says". The differences are listed under "1. Your mock and the spec" below.

**Tools.** The page is written in TypeScript. Its tools are free and open: Node.js (already on this laptop), TypeScript, esbuild, Playwright, marked and DOMPurify. Every license is on the allowed list. Browser tests use Microsoft Edge, which is already installed. Edge runs on the same engine as Workshop's panel, so no browser is downloaded.

**Time.** About 12 to 18 Claude sessions (roughly 18 to 36 hours of Claude's work). MVP 1 was estimated the same way and finished in 3 days, so the lower end is likelier. Your time is about 5 to 8 hours, spread over the sprints.

**Six questions need your answer before sprint 4.** They are in section 4. The most important is question 1. As the spec is written today, a model you download from the Local page gets a context of 8,192 tokens. Workshop's chat needs at least 32,768, so those models would not work in Workshop's chat.

---

## 1. Your mock and the spec

**From your mock (the look):**

- **Colours and type:**
  - dark background, panels and lines;
  - the orange accent;
  - green for the Local tab and selection, orange for Discover;
  - the system font (nothing loaded from outside);
  - rounded corners.
- **Layout:**
  - title bar about 58 px tall;
  - left menu 56 px wide, widening to 150 px with the › toggle;
  - list on the left (about 38 % of the width), details on the right.
- **Elements and wording:**
  - the list rows and filters;
  - the details panel;
  - the fit badges;
  - Discover's search box, sort menu, type chips and format box;
  - the "Fits my machine" switch;
  - the quantization table with "Recommended";
  - the download bar in the title bar;
  - the "Scroll sideways for more" hint on wide tables.
- **Calculations:**
  - the fit badges (needed memory = size × 1.2);
  - "Recommended";
  - "Fits my machine".

  The spec copies these from your mock.

**From the spec (the behaviour and the safety rules):**

- **Name and mark.** The product is "Runvil Gateway" with the Runvil icon. The mock says "PromptForge Gateway" with a "P" mark.
- **Data comes from the Gateway.**
  - Your mock calls Hugging Face straight from the browser; the page asks the Gateway instead (R-74).
  - Your mock has 9 sample models and made-up hardware numbers. They are removed (R-84).
  - Hardware numbers are read only. Your mock lets you edit them in pop-up boxes; those are removed (R-82).
- **Addresses.** Each screen has an address, such as `#/local` and `#/discover`, so Workshop can open Local and the browser's Back button works. Your mock has none.
- **Safety (R-73 to R-85):**
  - no script inside the page itself;
  - every name and error is shown as plain text;
  - model descriptions are cleaned before they are shown;
  - strict browser protections;
  - no keys in the page.

  Your mock's cleaner misses several cases (for example `javascript:` links written in Markdown), so the page uses the spec's cleaning rules instead.
- **Behaviours the mock leaves out:**
  - load progress, "Loading…" and "Downloading…" on rows;
  - the "Unloaded X to make room" note;
  - a failed model's error;
  - green and red notices;
  - the confirmation panel before removing;
  - the downloads' finished, failed and cancelled notices.

**Where they disagree** (the spec wins in each case, under R-70):

| Topic | Your mock | The spec |
|---|---|---|
| A model's details on Local | Every quantization of the model, each with a Download button that does nothing | One row: its quantization, size, fit badge, and Load or Download |
| Local list rows | Likes, downloads and age on the right | Not listed (S-20.9) |
| Details extras | Parameters, a short blurb and a sample description | "Vision" and "<n>k context" from the model's file (S-20.10) |
| Removing | At once, with no question | The page asks first and says how much it frees (S-20.12, S-20.13) |
| "✓ Downloaded" in Discover | Matched by name | Matched by the library's record of the repo |
| "No disk space" | The quantization's size | Everything the download fetches, including the vision part |
| "<n> parts" | Counts files | Read from the file name (`-00001-of-<n>`) |
| Where pictures come from | Vendor logos chosen by name | The publisher's picture from Hugging Face, else the page's own mark |
| Discover's own Local/Remote tabs | Yes | Not needed: Local and Remote become separate pages (your decision) |

**Where the spec disagrees with your newer decisions:**

- **Separate Local and Remote pages.** S-20.7 still describes one "Model hub" with Local and Remote tabs and a menu of Model hub, Profiles, Secrets and Settings. Your decision of 2026-11-18 makes Local and Remote separate pages. DECISIONS.md does not record it yet. Question 4 confirms the details. You may want to record it on the spec side.
- **Progress inside Workshop's panel.** The contract (C-8.2) says the page in Workshop's panel "shows no progress of its own". The spec (S-20.4, S-20.11, S-20.18) shows load and download progress on the model's own row there, and hides only the overall progress line. See question 5.

**Things neither the mock nor the spec covers, which I settle the minimal way** (tell me if you disagree):

- **The left menu shows only Local in MVP 2.** Remote, Profiles, Secrets and Settings appear when they are built. There are no greyed-out placeholders.
- **No vendor logos.** The hardware pills use plain icons. The mock's NVIDIA leaf would be wrong on this Intel laptop anyway. This also leaves PLAN.md's logo question (9) for later.

## 2. Sprints, milestones and what you can try

Every milestone ends as in MVP 1:

- tests pass;
- a short note on what the Gateway now does;
- a review by a fresh helper;
- fixes made test-first;
- all the local checks pass;
- a commit and push.

**Sprint 4: The empty page**

- **4.1 Tools.**
  - A `web` folder for the page, with TypeScript, esbuild and Playwright.
  - The checks before every push gain:
    - the TypeScript type check;
    - the browser tests;
    - a license check of every web library;
    - a check that the built page matches its source;
    - the 500-line limit for TypeScript files;
    - the ID check reading the browser tests.
  - First, a look at Workshop's own code, to see how its panel frames the page, before anything depends on it.
- **4.2 Serving and signing in.**
  - The Gateway serves the page at `/config/`, with the spec's browser protections.
  - The sign-in link (`/auth?key=…`) sets a cookie the browser keeps.
  - A second launch of `runvil-gateway.exe` opens the page in your browser. `--print-url` and `--browser` work as the contract says.
- **4.3 The frame.**
  - The title bar, the left menu and the screen addresses.
  - The two ways of opening the page (browser, or Workshop's panel through its message bridge).
  - The error notices and the "not signed in" message.
  - The four hardware pills (graphics memory, memory, free disk, processor) from the new `/admin/system`.
- **Try it:**
  - In a browser: with Workshop running, double-click `runvil-gateway.exe` in `%LOCALAPPDATA%\Runvil`. The page opens, titled Runvil Gateway, with your memory and disk shown and an empty Local list.
  - In Workshop: open the Gateway panel. The same page shows, on Local.

**Sprint 5: Your models**

- **5.1 The list.**
  - `GET /admin/library` lists the settings file's model and every model the Gateway downloaded into its models folder.
  - `GET /admin/model-info` reads a model file's header for "Vision" and its context.
- **5.2 Load and unload.**
  - `POST /admin/load-model`, `POST /admin/unload-model` and `GET /admin/load-progress`.
  - Loading a model unloads the one before it. The spec's default is one loaded model at a time.
- **5.3 The Local screen.**
  - The list with its All, Downloaded and Available filters.
  - The details panel with its fit badge.
  - Load and Unload with progress.
- **Try it:**
  - Qwen3-4B is listed as loaded.
  - Unload it: it leaves Workshop's model picker.
  - Load it: the page shows "Loading… n %", and it comes back in the picker.

**Sprint 6: Find and download**

- **6.1 Hugging Face through the Gateway.**
  - Search.
  - A model's page.
  - Its description (README).
  - Its list of quantizations, with sizes and what is already downloaded.
- **6.2 The download manager.**
  - Start, list and cancel downloads.
  - Checksums, resuming and the free-space check.
  - A finished download becomes a model on the Local list. The vision file comes too when the repo has one.
- **6.3 Discover.**
  - The search screen with sort, type chips and "Fits my machine".
  - A model's quantization table with "Recommended" and the Download buttons.
  - Its cleaned description.
  - Download progress in the table and in the title bar.
- **Try it:**
  - Search "qwen3" and open a small model.
  - Download one quantization: watch the progress, cancel, start again (it resumes).
  - When it finishes, it is on the Local list. Load it, then chat with it in Workshop (see question 1).

**Sprint 7: Finish**

- **7.1 Remove from disk** (only if you say yes to question 2). The page asks first and says how much space it frees. Files another model still uses are kept.
- **7.2 Real-world checks and review.**
  - A browser test against the real Hugging Face, with one small download (under 3 GB, into a temporary folder that is deleted afterwards).
  - The real-model suite.
  - A full review of MVP 2.
  - One plain-language summary for you.
- **Try it:** the whole Local page in Workshop and in a browser, end to end.

## 3. New tools and libraries

All of these are within the 15 allowed licenses.

| Tool or library | Version | License | Why |
|---|---|---|---|
| Node.js | 26.13.1, already installed | MIT | Runs the page's build tools and browser tests. Nothing is installed system-wide |
| TypeScript | 7.0.2, with its Windows compiler package `@typescript/typescript-win32-x64` | Apache-2.0 | The page's language (R-91) and its type check |
| esbuild | 0.28.2, with `@esbuild/win32-x64` | MIT | Turns the TypeScript into the one `app.js` the Gateway serves |
| Playwright (`@playwright/test`, `playwright`, `playwright-core`) | 1.65.1 | Apache-2.0 | Browser tests (R-72). It drives the installed Microsoft Edge, which runs on the same engine as Workshop's panel, so no browser is downloaded |
| marked | 18.2.1 | MIT | Turns a model's Markdown description into HTML. Bundled into `app.js` |
| DOMPurify | 3.4.18 (brings `@types/trusted-types`, MIT) | MPL-2.0 or Apache-2.0 | Cleans that HTML, set to the spec's allow-list (R-75, S-3.14). Bundled into `app.js` |

- **Download size:** about 70 MB of libraries. They go into the project's `web\node_modules` folder only.
- **Rust:** probably one new library, `hmac` (MIT or Apache-2.0), to make the sign-in cookie. Everything else uses what MVP 1 already has. If another Rust library turns out to be needed, it comes to you first with its license.

## 4. Open questions for MVP 2

1. **The context of a model you download.**
   - **The problem:**
     - The spec (S-11.4) gives a model found in the models folder a context of 8,192 tokens.
     - Workshop's chat needs at least 32,768.
     - So a model you download and load from the Local page would not chat in Workshop.
   - **Suggested:** ask the spec side to give such models 32,768 tokens with half-size conversation memory, like the first-run model. A model whose own maximum is smaller would get its maximum.
   - **The catch:** a bigger model at 32,768 may not fit in 16 GB. The page would then show the model server's error.
   - The other way, a context setting per model on the page (S-20.30), is a bigger change, for later.
2. **Remove from disk: now or later?**
   - **The case for now:** it is on the Local page in both your mock and the spec, and downloads are 1 to 5 GB each.
   - **The case for later:** it was not in your list, and it adds about half a sprint (7.1). Without it, the only way to free space is deleting the whole `gateway-v2` folder.
   - **Suggested:** now.
3. **"Choose which model Workshop uses."**
   - Loading a model on the Local page makes it the model in Workshop's picker, and unloads the one before.
   - After the Gateway restarts, the start-up model (Qwen3-4B) is loaded again.
   - Making your choice survive a restart needs the Profiles screen and saving settings, which are later stages.
   - **Suggested:** this is enough for MVP 2.
4. **The separate Local page, in detail.**
   - **Suggested:**
     - The left menu item is called "Local".
     - Its screen title is "Local".
     - "＋ Add a model" on it opens Discover (`#/discover`), with "← Back" returning to Local.
     - Discover drops your mock's own Local/Remote tabs.
     - Workshop's `#/local` opens it.
   - The spec (S-20.7) still says "Model hub" with tabs.
5. **Progress inside Workshop's panel** (C-8.2 against S-20.4).
   - **Suggested:** follow the spec's finer reading.
     - In Workshop's panel, a model's own row shows its load or download progress.
     - Only the title bar's overall download bar is hidden, because Workshop shows its own.
6. **The Runvil icon.**
   - The contract (C-8.1) needs the page to serve `icons/runvil-icon.png` and a double-size copy.
   - Under the start-fresh rule I cannot take the old Gateway's.
   - **Suggested:** use the Runvil icon from Workshop's public code, which the rules allow me to read. The other choice is a plain placeholder mark until you supply one.

## 5. Proposed for the later list

These are not in MVP 2. With your OK they go into LATER.md:

- **Other places models are found:**
  - models already in the Hugging Face cache, LM Studio or Ollama;
  - scan folders and chosen download folders (S-19.6, S-19.10 to S-19.19, S-18.22 to S-18.25).

  MVP 2 lists only the settings file's model and what the Gateway itself downloaded.
- **Gated and private Hugging Face models.** These need the saved Hugging Face token, which comes with Secrets in stage 4. Until then they are refused, with Hugging Face's message.
- **Faster downloads (Xet, S-18.9 to S-18.11) and ModelScope.** MVP 2 downloads over plain HTTPS, as MVP 1 does.
- **The "changes not applied" bar** (S-20.21, `GET /admin/config-dirty`). MVP 2 changes no settings, so there is nothing to apply.
- **Making the chosen model survive a restart** (Profiles, S-20.22).
- **A context or other load settings per model on the page** (S-20.30).
- **The rest of the Local page's planned extras:**
  - "Show in Explorer" (S-20.34);
  - favourites (S-20.35);
  - low-disk warnings (S-20.39);
  - finer "fits" marks (S-20.40);
  - "Gated" and "Private" badges (S-20.42).
- **Other computers:** refusing the page and its routes to other computers with a 403 (C-10.4, S-3.4). MVP 2 still listens only on this computer (127.0.0.1), as MVP 1 does. The check itself is stage 3.
- **Extras from your mock that the spec leaves out:**
  - likes, downloads and age on Local rows;
  - every quantization in a local model's details;
  - parameter counts.
- **Browsers other than Edge** (Chrome, Firefox) go to QA.md, as R-87 says.
- **Web library checks:** the security advisories of the web libraries (`npm audit`), which needs the network; MVP 2 checks their licenses only.

## 6. Time

| Sprint | Sessions | Claude's hours |
|---|---|---|
| 4 The empty page | 3–5 | 5–10 |
| 5 Your models | 3–4 | 4–8 |
| 6 Find and download | 4–6 | 6–12 |
| 7 Finish | 2–3 | 3–6 |
| **Total** | **12–18** | **~18–36** |

**Your time, about 5 to 8 hours over 1 to 3 weeks:**

- answering these questions (about 30 minutes);
- 30 to 60 minutes of trying it per sprint;
- 10 to 15 minutes per milestone summary (12 milestones).

**What could stretch it:**

- how Workshop's panel frames the page (checked first, in 4.1);
- browser tests that fail only sometimes;
- Hugging Face's answers changing shape;
- reading graphics memory on the Arc, where graphics memory is part of the computer's memory;
- larger models not fitting in 16 GB;
- fixes after reviews.

---

## For the reviewer

### Sources

- **The spec:** REQUIREMENTS R-70 to R-85 and R-91; SPEC sections 3, 9 to 12 and 17 to 20, as listed below; COMPATIBILITY C-3.5, C-3.6 and C-8.1 to C-8.5.
- **The design:** the owner's gist, revision `a1793bd`, read by a helper. The copy was in a temporary folder, deleted afterwards.
- **npm registry metadata** for versions and licenses, on 2026-11-19.
- **Not used:** `cppalliance/runvil-gateway`, under the start-fresh rule.

### Contract and spec items in MVP 2

**Contract (C-):**

- C-8.1.
- C-8.2.
- C-8.3.
- C-8.4: the Gateway's side.
- C-8.5: the routes the Local page calls.
- C-3.5: the browser hand-off.
- C-3.6: `--print-url` and `--browser`.

**The page (S-20):**

- S-20.1 to S-20.11.
- S-20.12 and S-20.13, if question 2 is yes.
- S-20.15 to S-20.18.
- S-20.29.
- S-20.5: partly built (no `config-dirty`).

**Access and safety (S-3):**

- S-3.2: the page itself without a key, from this computer; partly built.
- S-3.3, S-3.13, S-3.14.
- S-3.8, S-3.9 and S-3.10, as the panel needs them: location codes and hidden paths for key holders.

**Library, loading and hardware:**

- S-9.7, S-9.16, S-9.17.
- S-10.5, S-10.8, S-10.22.
- S-10.11: `max_loaded_models`, default 1.
- S-12.9 and S-12.10: card memory from `llama-server --list-devices`, the source the MVP's build already gives; RAM, CPU and disk through `windows-sys`.
- S-11.4: as question 1 decides.

**Hugging Face and downloads:**

- S-17.13, S-17.14, S-17.16, S-17.17, S-17.18.
- S-17.19: partly built.
- S-18.6, S-18.15 to S-18.21, S-18.29.
- S-19.7, S-19.14.
- S-19.24, S-19.25 and S-19.28, if question 2 is yes.

**Requirements:** R-71 to R-85 (each with a test), R-72 and R-91.

**Bookkeeping:**

- Every ID above comes off `not-yet-built.txt` when it is fully built.
- Partly built IDs stay on the list marked "partly built", as the sprint-1 rule says.
- Every other ID stays on the list.

### Code layout (for the owner's approval)

| Place | Owns |
|---|---|
| `web/` (new) | The page's TypeScript (`src/`), its HTML and CSS, `package.json` and `package-lock.json` (exact versions), `tsconfig.json` (strict), the esbuild script and the Playwright tests (`tests/`). The built `app.js`, `app.css`, `index.html` and icons go to `web/dist/` and are committed |
| `crates/gateway` new modules | `web` (serves `web/dist` built into the executable with `include_bytes!`, plus the S-3.13 headers), `auth` (`/auth`, the cookie, `Sec-Fetch-Site`), `library` (S-9.7, S-19.7, GGUF header reading), `hf` (the `/admin/hf/*` routes), `downloads` (the job manager), `system` (S-12.10). Load and unload routes join the existing `llama` and `http` modules |
| `crates/gateway-conformance` | New outside-only `C-8` and `C-3.5`/`C-3.6` tests, and the R-73 to R-85 header and route checks |
| `crates/gateway-fakes` | The fake Hugging Face gains search, model pages (`?blobs=true`), README, and avatars that answer 404 |
| `crates/xtask` | `web-check`: the license allow-list for every package in `package-lock.json`, `dist/` freshness, and the 500-line limit for `.ts`. The ID check also reads test titles in `web/tests/` |

**Why the built page is committed.** So that `cargo build`, `cargo nextest` and the conformance suite never need Node. Only the web checks do. A pre-push check rebuilds `web/dist` and fails if it differs from what is committed.

### Checks before every push (added to MVP 1's list)

- `npm ci` in `web` (offline from the cache after the first run).
- `npx tsc --noEmit`.
- `npm run build`, then `cargo xtask web-check`.
- `npx playwright test`, with Edge, against the built executable started by the tests in a temporary home.

R-91 asks for the type check "in CI". There is no CI until stage 6, so it runs here, like every other check.

### Browser tests

- **Both modes (R-72):**
  - opened through `/auth` in a browser context;
  - inside a stand-in Workshop page. The stand-in is a parent page on a second loopback port that speaks the bridge and forwards to the Gateway with the key.
- **No outside requests:**
  - Every test fails on any request to a host other than the Gateway and the stand-in, except avatar pictures (S-20.29).
  - Avatars point at the fake Hugging Face.
- **Model card cleaning (R-75):** a test card with:
  - `<script>`, `on*` attributes, `style`, `data-` attributes;
  - `javascript:` links in Markdown and HTML;
  - `<iframe>`, `<form>`, SVG and `data:` links.
- **Test names** start with the ID, as in the Rust tests (`s20_9_…`).

### Risks

- **Workshop's panel and the page's protections.**
  - S-3.13's `frame-ancestors 'none'` and `X-Frame-Options: DENY` would block framing if Workshop relayed them unchanged. S-3.13 says Workshop serves the page under its own policy.
  - 4.1 checks Workshop's proxy (`gateway_config.rs`) before building on it.
  - If it relays them, the owner is asked.
- **Card memory on the Arc 140V.**
  - The card shares the computer's memory.
  - `--list-devices` reports 8 GB, and its "free" figure may not mean much.
  - The fit badges follow the spec's formula. QA.md gets a note.
- **Hugging Face's search answers** are passed through unchanged (S-17.13), so the page depends on their shape. The fake copies saved real answers.
- **Playwright with Edge** depends on the installed Edge's version. Edge updates itself, so a test run can change between days.
