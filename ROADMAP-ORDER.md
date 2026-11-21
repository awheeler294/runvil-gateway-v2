# Roadmap order: a check of your proposal

Written 2026-11-21. You proposed an order for the features in
[ROADMAP-MENU.md](ROADMAP-MENU.md). This file checks that order against what
each feature needs first, using the menu's "Before" lines and the spec IDs
behind them. It is a check only: no code was changed. Your order is kept
wherever it works. Feature numbers are the menu's. "a" and "b" mark the parts
of a split feature.

## The checked order

**Batch 1: drop-in basics** (16 to 21 sessions)
1. 3 Open questions and small fixes: small, 1
2. 38a Docs made from the code, first part: medium, 1 to 2
3. 4 File places and old settings files: large, 3 to 4
4. 5 Profiles and switching them: medium, 1 to 2
5. 6 Tray, Launch at Login, installer, command line, clean stop: 2 to 3
6. 7 Who may connect: medium, 2
7. 8 Model servers: records, leftovers, restarts: medium, 2
8. 9 Newest llama.cpp, updates, fallback: large, 4 to 5

(Features 1 and 2 are already done: 8.1 to 8.3 were reviewed on 2026-11-20,
and the browser tests are back in the pre-push checks since 2026-11-21.)

**Batch 2: deeper model handling** (19 to 24 sessions)
1. 22 Models already on the computer: large, 3 to 4
2. 10 Model names and the model list: large, 3
3. 11 Loading and unloading, the rest: large, 3 to 4
4. 12 Load settings and model server options: large, 3 (moved up)
5. 13 Graphics cards, memory and fitting: large, 4 to 6
6. 23 Downloads, the rest: large, 3 to 4

**Batch 3: online** (18 to 21 sessions)
1. 26 Settings: staging, applying, saved keys: large, 3
2. 37a The complete admin API, core: large, 3 to 4
3. 38b Docs made from the code, second part: small to medium, 1 to 2
4. 25 Hugging Face token, gated and private models: medium, 2 (moved from batch 2)
5. 29a Online providers, the core: large, 4 to 5
6. 34a The Remote page: medium, 2
7. 31 Web search: small to medium, 1
8. 21 Embeddings and rerank: medium, 2

**Batch 4: the rest, in your order with the moves below** (54 to 65 sessions)
1. 32 Dictation: large, 3
2. 14 More request routes: large, 3 to 4
3. 15 Request clean-up: large, 3
4. 16 Thinking and sampling: 2 to 3 (moved from batch 2)
5. 17 Tool-call repair: large, 3
6. 18 Streaming, waiting lines, stopping replies: large, 3 to 4
7. 30 Online providers, extras, with 34b: large, 3 (added)
8. 35 Settings, Secrets and Profiles screens: large, 3 to 4
9. 36 Local and Discover extras: large, 3
10. 27 Security extras, with the scoped keys from 37: large, 3 to 4
11. 28 Logs and the request monitor: 2 to 3
12. 24 ModelScope and faster downloads: large, 3 (added)
13. 19 Pictures, audio and video: large, 4 to 5
14. 20 Adapters and helper models: large, 3
15. 33 Other engines: large, 4 to 6
16. 39 Agent tools, with the last pieces of 37: large, 3 to 4
17. 40 Linux and macOS: large, 3 to 4
18. 41 Releases and last checks: medium, 2
19. 42 The spec's own "later" items: small, 1

## Changes from your proposal

- **38 split, only part a early:** generating the route docs and the page's types early is good (each later route gets its description as it is built, and pages 34 to 36 get ready-made types), but the settings schema describes the settings that 4 rewrites and the shape that 26 adds, and the scope marks need scoped keys (27 and 37).
- **10 before 11 (batch 2):** loading a model by the name a request gives needs 10's naming rules first.
- **12 moved from batch 4 into batch 2, before 13:** 13 builds on 12's load settings, and 21 in batch 3 needs 12 too.
- **13 after 11:** the fitting rules lean on 11's load routes (S-10.5 to S-10.7, S-10.28).
- **25 moved from batch 2 to batch 3, after 26 and 37a:** the token is staged like any setting and saved encrypted (S-17.8 builds on S-2.7 and S-2.13, which are 26's).
- **16 moved from batch 2 to batch 4, after 14 and 15:** filling in sampling and thinking hooks into 15's clean-up steps (S-5.1, S-5.27) and also covers 14's routes (S-6.7, S-6.8).
- **37 kept beside 26, but split:** its core goes right after 26 so 25, 29, 31 and 32 build their settings changes with revision checks and dry runs from the start; its scoped keys need 27's named keys (S-3.16).
- **29 kept in batch 3, but split:** it also covers routes and features of 14, 18 and 21, which are not built yet.
- **34's last item waits for 30:** S-20.43 ("more controls for connections") shows 30's features.
- **30 added (missing from your list):** after 18, because some of its items extend 14's routes (S-16.44, S-16.50).
- **24 added (missing from your list):** anywhere after 23; placed with 19 and 20.

## Splits

- **38a** (batch 1): the OpenAPI document made from the routes (E-2.1, E-2.2 without the scope mark), the committed copy and the checks that keep it true (most of E-2.5), and the page's TypeScript types made from the Rust types.
  **38b** (batch 3, after 37a): the settings schema (E-2.3), the `/docs` page (E-2.4; its About link waits for 35) and the rest of E-2.5. The scope mark (`x-scope`) goes with 27.
- **37a** (batch 3, after 26): revisions, dry runs, structured errors, the shared rules, settings sections, local model entries, aliases, profiles, the change set and apply, the change log, export and import, comments kept, the log level setting (E-1.1 to E-1.8, E-1.11, E-1.12, E-1.15, E-1.16, E-1.19, E-1.21, E-1.22, part of E-1.23).
  The rest goes with the feature that makes the thing it manages: online models, connections, secrets and the cloud sheet's address (E-1.9, E-1.10, E-1.14, rest of E-1.23) with 29; speech models (E-1.13) with 32; scoped keys (E-1.17, E-1.18) with 27; capabilities (E-1.20) and the agent-related fields of E-1.15 and E-1.16 with 39.
- **29a** (batch 3): connections, online models, chat completions to OpenAI-style, Anthropic and Gemini providers with translation, and the cloud sheet.
  The online side of other routes goes with the feature that builds each route: old-style completions, Responses and Anthropic Messages (S-16.4's other rows, S-16.14) with 14; request ids and cancelling for online requests (part of S-16.10) with 18; embeddings and rerank (S-16.5) with 21.
  *Alternative:* move 14 and 18 into batch 3 before 29 and keep 29 whole. That adds 6 to 8 sessions to batch 3.
- **34a** (batch 3): the Remote page without S-20.43. **34b** (S-20.43) with 30.

## Decisions to answer before each batch

**Settled by the spec update of 2026-11-21** (SPEC-UPDATE-2026-11-21.md): several tool calls per reply (D-116, feature 17); PLAN.md question 4 and the whisper.cpp download (D-119, D-121, feature 32); question 5, the cloud sheet schema (R-69, feature 29); question 8, Hugging Face errors as 502 (D-111); question 11, the old-Gateway rules (D-101, D-118; C-16.3 and R-28 removed). Cross-site blocking (S-3.18) leaves feature 27: it is required now (D-108) and comes first in sprint 9. The `.env` reader switches to `dotenvy` (R-7, the owner, 2026-11-21).

**Batch 1**
- Before 3: your answers to OVERNIGHT-DECISIONS 34 and 58, the LATER.md ideas listed in feature 3, and PLAN.md questions 7, 8 and 9 (64 and 69b were answered on 2026-11-21).
- Before 38a: your OK for the TypeScript part (a library or a generated folder); the new libraries, each with its license; any change to how routes are declared (the code organization is yours to approve); and a yes to building docs before the admin API, although ENHANCEMENTS.md says to build 37, 38, 39 in that order.
- Before your trial of 4: how you try it, since it would use your real `.runvil` folder (building and tests can go ahead).
- Before 6: Launch at Login writes to the Windows registry and the installer's speech choice is read from it (C-3.10, C-3.11), and CLAUDE.md forbids helpers to touch the registry. Please confirm that tests use a stand-in and only your hand test touches the real entry.

**Batch 2**
- Before 22: PLAN.md question 10's "Clear" point (S-19.26 against S-19.38).
- Before 22 and 23: question 10's remembered download folder (S-18.24 and S-19.19).
- Before 12: trying a failed `--help` read again (LATER.md).

**Batch 3**
- Before 26: PLAN.md questions 2 (saved keys on a settings round trip) and 6 (the key file on Windows).
- Before 29: question 5 (the cloud sheet schema matching the old Gateway's file), question 11's R-69, and question 10's status tags (S-16.2 against S-16.3).
- Before 34: question 1 (which Settings screens come first).
- Before 31: question 10's Brave `count` cap.

**Batch 4**
- Before 32: question 4, and fetching whisper.cpp from the old Gateway's release page (S-23.4).
- Before 17: question 10's status tags (S-7.1 against S-7.2); the several-tool-calls part waits for the spec side.
- Before 18: question 10's slot count (S-8.11).
- Before 28, 33 and 35: question 10's missing logs and engines screens (S-20.7).
- Before 35 and 36: question 1, if not already answered for 34.
- Before 28: whether model-server logs get cleaned up.
- Before 41: where releases go (C-13.1 names the old Gateway's repo), question 11 (C-16.3), and whether to compare with the old Gateway.
- 13, 33 and 40 need other hardware or other machines for full tries (QA.md).

## Sessions per batch

| Batch | Sessions |
|---|---|
| 1 | 16 to 21 |
| 2 | 19 to 24 |
| 3 | 18 to 21 |
| 4 | 54 to 65 |
| **Total** | **about 107 to 128** |

These come from the features' own sizes. The menu warns that, going by the pace so far, 150 to 250 sessions is more honest.

## Things to watch

- With 38a early, every later feature must write a description and an example for each new route and refresh the committed copy. This is a small cost per feature, and it is the point: the docs never fall behind.
- With 37a early, every later feature that adds settings (12, 13, 16, 19, 20 and others) must add each key's description and checks, so the schema and the admin routes stay complete.
- The keyless list and the this-computer-only list (feature 7) grow with every new route: 14, 21, 31 and others must mark their routes.
- Features 9 and 13 both look at the graphics cards (S-13.5 uses S-12.3's `nvidia-smi`). Build 9's part so that 13 can reuse it.
- Features 4 and 6 write the first-run settings, with speech included, long before dictation (32) exists. Feature 32 must accept what they wrote.
- After the 29 split, features 14, 18 and 21 must also cover online models. Until then the shared IDs stay marked "partly built".
- 22 comes before 10: the library's rows use model names, so 10's naming rules may touch them a little.
- Feature 35 shows an error from the public address (S-3.21), which is feature 27's and comes later. This is a small follow-up.
