# Old bugs checked against the new Gateway

Written 2026-11-21 for the owner.

**What was read.** The GitHub issues, open and closed, of the public
cppalliance repos runvil, runvil-docs, runvil-gateway, runvil-harness, the
runvil-plugin repos (bashkit, std, web) and runvil-workshop: 115 issues in
all (pull requests left out). Only what each bug was (its title,
description and the comments describing the problem) was used. No fixes,
pull requests, commits or code were opened or used, and no link was
followed.

**Skipped: 5** issues, because they lean on Unsloth Studio (none was about
the proof of concept): runvil-gateway#18, #32, #33, #34 and
runvil-workshop#20. Nothing from them is used below.

**Kept: 21** issues about what the Gateway does, as seen by Workshop, the
Harness, a browser or another program: 7 in (a), 14 in (b). The other 89
are in (c).

- (a) the new Gateway already has the feature: worth a test that the old
  bug cannot happen. The IDs are the spec (S-) and contract (C-) items it
  touches.
- (b) the feature is not built yet: the feature number and name are from
  ROADMAP-MENU.md.
- (c) not about the Gateway's behavior, or out of scope for now.

## (a) Features the new Gateway already has (7)

- `runvil-gateway#10` — A settings file with an empty key was refused with
  a message naming a setting that does not exist. The new Gateway names
  `server.api_key`; a test should pin the wording. **S-2.5, S-2.15**
- `runvil-gateway#22` — The Discover search box lost letters when typing at
  a normal speed, because the list refreshed under the typing. **S-20.15**
- `runvil-workshop#6` — With a Gateway left running from an earlier
  session, a new launch never came up and Workshop kept retrying; the
  running Gateway's `gateway.json` was not accepted. **C-1.4, C-3.3, C-3.5**
- `runvil-workshop#11` — One model in the list with an unfamiliar
  "thinking" value made Workshop throw away the whole model list. The
  Gateway side: only ever send `never`, `always` or `switchable`.
  **C-5.1, C-5.2**
- `runvil-workshop#17` — A model downloaded through the Gateway and
  running did not appear in Workshop's model menu. The Gateway side: once a
  load finishes, the model list and the progress stream must show it at
  once, without a restart. (Adding it to a profile is feature 5 and 26.)
  **S-20.11, S-10.4, C-7.4**
- `runvil#64` — A model server's refusal came back only as "returned 400",
  without its own explanation, and nothing was logged, so a bad request
  took a long hunt to find. The new Gateway passes the model server's
  status and message on. (Rewriting older tool calls for online providers
  is feature 15 and 29.) **S-4.18, C-4.4**
- `runvil#70` — Thinking models were cut off after a fixed 2 minutes even
  while still working, and thinking could not be switched off on models
  that allow it. The new Gateway's local chats use a long first-reply limit
  and a pause limit instead, and switch thinking the way each template
  expects. (Online providers are feature 29.) **S-8.5, S-8.6, S-6.13 to
  S-6.15, C-4.5**

### Tests (2026-11-21)

Outside tests that would catch each bug, run against the current Gateway.
Nothing in the Gateway was changed.

- `runvil-gateway#10` (empty key) → already caught by
  `c12_5_s1_1_a_broken_settings_file_is_logged_and_nothing_is_published`
  and `c3_2_c12_5_a_detached_launch_that_fails_says_why_in_the_log`, which
  check the exact words `server.api_key must not be empty` → **PASSES**;
  nothing added. NOT TESTED: a `${VAR}` key that turns out empty (`${...}`,
  S-2.3, is not built), and a file with no key at all (S-2.15: a key is
  then made and saved, not built yet).
- `runvil-gateway#22` (Discover box losing letters) →
  `s20_15_typing_quickly_while_results_arrive_keeps_every_letter_in_a_browser`
  and `..._in_workshops_panel` (`web/tests/discover-typing.spec.ts`) → **PASSES** in Chrome (browser
  run 13, 2026-11-21; run 12 failed only on the test's own long made-up
  name, which the page shortens on purpose, since fixed).
- `runvil-workshop#6` (running Gateway not accepted) →
  `c1_4_c3_5_a_gateway_left_running_from_an_earlier_session_is_attached_to_and_kept`
  → **PASSES** (started by Workshop or directly).
- `runvil-workshop#11` (unfamiliar "thinking" value) →
  `c5_1_c5_2_s6_21_every_entry_says_never_always_or_switchable_whatever_the_template`
  and `s6_21_c5_1_a_thinking_setting_other_than_the_three_stops_start_up_naming_it`
  → **PASSES**.
- `runvil-workshop#17` (downloaded model missing from the list) →
  `s10_4_c7_4_s10_23_s9_1_a_downloaded_model_once_loaded_is_listed_and_shown_at_once`
  → **PASSES**. The page's refresh after a load is already in the
  `s20_11_...` browser tests. NOT TESTED: a chat that waits for a load
  already running (that part of S-10.4 is not built).
- `runvil#64` (model server's message lost) → already caught for streamed
  chats by
  `c4_3_c4_4_s4_18_c11_2_the_model_servers_own_errors_keep_their_status_and_message`;
  added
  `s4_18_c4_4_a_plain_chat_gets_the_model_servers_own_status_and_message_whatever_its_body`
  (plain chats, a 403, a body without a message, a long message) →
  **PASSES**. NOT TESTED: the other model routes (not built); a log line
  (the spec does not ask for one).
- `runvil#70` (thinking cut off; thinking not switchable off) →
  `s8_5_s8_6_c4_5_a_long_steady_thinking_phase_is_never_cut` and
  `s6_15_s6_14_c4_1_thinking_is_switched_off_the_way_each_switchable_template_expects`,
  beside the existing time-limit tests in `tests/models/limits.rs` →
  **PASSES**. NOT TESTED from outside: the default 20-minute and 2-minute
  limits themselves (an inside test checks them; waiting minutes is too
  slow); online providers (not built).

## (b) Features not built yet (14)

- `runvil-gateway#2` — Starting without a home folder failed even for
  `--help` and the diagnostics report, which do not need one. Feature 6
  (Tray, Launch at Login, installer and command line).
- `runvil-gateway#20` — Opening the address the Gateway prints shows only
  "not found". The spec keeps this for the first release (S-20.44 is on
  its "later" list). Feature 42 (The spec's own "later" items).
- `runvil-gateway#21` — Speech on Windows only worked with an NVIDIA card,
  because one fixed speech build was used whatever the hardware. Feature 32
  (Dictation).
- `runvil-gateway#24` — After "Apply" the page showed the new settings
  while the Gateway still ran the old ones until a manual restart.
  Feature 26 (Settings: staging, applying and saved keys).
- `runvil-gateway#25` — "Test Connection" said a made-up Hugging Face token
  was valid. Feature 25 (Hugging Face token, gated and private models).
- `runvil-gateway#26` — Any program on the computer could read every saved
  provider key in plain text without the Gateway's key. Feature 26 (and 7,
  Who may connect).
- `runvil-gateway#27` — The Profiles screen showed its heading twice and
  left a wide empty gap. Feature 35 (Settings, Secrets and Profiles screens).
- `runvil-gateway#28` — The status line said "0 models" while the active
  profile had two. Feature 35.
- `runvil-gateway#29` — Removing one speech model from a profile failed
  with a raw error, and the page gave no hint which one could go first.
  Feature 35 (and 32).
- `runvil-gateway#30` — "Set Active" on a new, unapplied profile chose "No
  profile" instead, which then stuck after a restart. Feature 35 (and 5,
  Profiles and switching them).
- `runvil-harness#12` — A local model never got several tool calls in one
  reply, because the Gateway never asked llama.cpp for that. Feature 17
  (Tool-call repair; S-7.21). Note: the spec says the Gateway does not
  send this setting to the model server, so this may need your answer.
- `runvil-workshop#16` — Dictation stopped working while a model was
  downloading. Feature 32 (and 23, Downloads: the rest).
- `runvil#72` — A settings file from an older version stopped the Gateway
  at start, and the reason was only in the log. Feature 4 (The contract's
  file places and old settings files; C-12.3).
- `runvil#171` — On a fresh install a small model was started with a
  4,096-token context although it supports 32K, so Workshop refused it
  after download; Discover had shown it as a fit. Feature 13 (Graphics
  cards, memory and fitting) and 36 (Local and Discover extras).

## (c) Not relevant (89)

### Docs only
- `runvil-docs#4` — README and guide wording for macOS installs. Docs only.
- `runvil-docs#6` — Guide names the wrong error kind for a too-long prompt.
  Docs and Harness only.
- `runvil-docs#7` — Guide describes the wrong moment a missing Pack is
  refused. Docs and Harness only.
- `runvil-gateway#5` — README said there were no releases. Docs only.

### Feature requests
- `runvil-gateway#14` — Look into a faster Apple speech engine. Feature
  request, macOS.
- `runvil-gateway#15` — A catalog of paid online models with a key screen
  per provider. Feature request.
- `runvil-gateway#16` — An updatable file listing providers and models.
  Feature request.
- `runvil-gateway#17` — Vendor logos on the Settings page. Feature request.
- `runvil-gateway#31` — Apply a new style guide and a left side menu.
  Feature request.
- `runvil#20` — A text-to-speech route. Feature request (the spec keeps it
  for later, C-15.3).
- `runvil#26` — Installer writes an `.env` file with empty key slots.
  Feature request.
- `runvil#86` — One installer for all parts on every system. Feature
  request.
- `runvil#173` — A running list of Gateway ideas (updates, context size,
  token counts). Feature request.
- `runvil#196` — A command-line way to step through prompts. Feature
  request; its comments mention a key needing a restart (see
  runvil-gateway#24).

### Linux or macOS only
- `runvil-gateway#19` — Speech downloads about 640 MB on first start on
  macOS and Linux without asking. macOS/Linux installs.
- `runvil-gateway#23` — The secrets file was readable by other users on
  Linux. Linux only (feature 40 later).
- `runvil#53` — The macOS app was reported as damaged (not signed). macOS
  only.
- `runvil#55` — Tracking list for the macOS install. macOS only.
- `runvil#59` — Build warnings in the tray code on macOS. macOS, code only.

### Releases, build and code layout (not behavior)
- `runvil#56` — Workshop release and download links out of date. Release
  housekeeping.
- `runvil#114` — Whether to upgrade older settings files; the old team
  chose not to. A decision, and a duplicate of runvil#72.
- `runvil#152` — Switch the command-line parser library. Code only.
- `runvil#174` — Toolchain setting broke builds for some developers. Build
  only.
- `runvil-workshop#18` — Tidy the old Gateway's error code. Code only.
- `runvil-workshop#19` — Make one old Gateway function testable. Code only.

### Workshop only
- `runvil-workshop#1` — Shortcuts wrong on non-QWERTY keyboards.
- `runvil-workshop#4` — Save and replay agent windows.
- `runvil-workshop#5` — No way for the page to save account settings.
- `runvil-workshop#7` — A session failed when an older connection was
  pushed (closed).
- `runvil-workshop#8` — A session looked closed while it went on (closed).
- `runvil-workshop#9` — An error lost its cause in the message.
- `runvil-workshop#10` — A session ignored its first model list (closed).
- `runvil-workshop#12` — Clean up a test shortcut.
- `runvil-workshop#13` — Agent window kept a model after its context was
  lowered.
- `runvil-workshop#14` — Closing the agent tab left no way back.
- `runvil-workshop#15` — Workshop's update check always failed.
- `runvil-workshop#26` — Workshop sent a round to the menu's model, not
  the one the prompt named.
- `runvil-workshop#27` — Workshop's chat prompt describes model switching
  wrongly.

### Harness, Engine and plugins only
- `runvil#30` — Make the store ordinary tool calls (done).
- `runvil#31` — Tool packs and a Task tool (done).
- `runvil#38` — A tool that writes crate READMEs (done).
- `runvil#48` — A Runvil command-line runner (done).
- `runvil#65` — A tool-less model call sent no reply event (closed).
- `runvil#69` — Prompts could no longer set temperature (closed).
- `runvil#111` — MCP support in prompts (done).
- `runvil#146` — JSON in Lua (done).
- `runvil#164` — MCP calls from scripts lacked their wrapper (done).
- `runvil#182` — Standard schema for prompt arguments (done).
- `runvil-harness#2` — Pack start-up scripts cannot pause.
- `runvil-harness#3` — Several tool calls at once in the Harness.
- `runvil-harness#4` — Prompts offered as MCP tools.
- `runvil-harness#5` — MCP results with several parts.
- `runvil-harness#8` — A URL library for Lua.
- `runvil-harness#9` — Outside crates cannot build file-system entries
  (closed).
- `runvil-harness#10` — A folder accepted as a run's input file.
- `runvil-harness#11` — Default model should meet the prompt's needs.
- `runvil-harness#20` — Avoid a needless copy (closed).
- `runvil-harness#22` — Remove randomness from Lua.
- `runvil-harness#29` — A model named directly gets a fixed small window.
- `runvil-harness#30` — One model call skips the size check.
- `runvil-harness#31` — The client misses a "too long" phrase late in an
  error.
- `runvil-harness#32` — The client always needs a key.
- `runvil-harness#33` — A code comment wrong about refused Packs.
- `runvil-harness#34` — A crash reads the same as a stop.
- `runvil-harness#35` — The client waits forever for a silent model list.
- `runvil-harness#36` to `#38` — Three code comments that say the wrong
  thing (run id, cancel handles, unread text). Counted as 3.
- `runvil-harness#39` — A refused prompt is not logged.
- `runvil-harness#40` — An empty model name starts a run with no model.
- `runvil-harness#41` — Unread messages left out of a report.
- `runvil-harness#42` — A heading on two lines loses its line break.
- `runvil-harness#43` — A saved reference fails after a tool call.
- `runvil-harness#44` — A store call fails after a cancelled task.
- `runvil-harness#45` — Plan mode judges a folder by its name.
- `runvil-harness#46` — A test can pass with the wrong number of rounds.
- `runvil-harness#47` — One tool setting has no effect.
- `runvil-harness#48` — The client cuts an error in mid-character.
- `runvil-harness#49` — A prompt can reach a timer by its id.
- `runvil-harness#50` — Prompts can replace basic Lua functions.
- `runvil-harness#51` — A tool that changes files can run beside others.
- `runvil-harness#52`, `#53` — Two code comments that say the wrong thing.
  Counted as 2.
- `runvil-harness#54` — A refusal message nothing can reach.
- `runvil-harness#55` — Inconsistent handling of broken text.
- `runvil-plugin-bashkit#1` — A sleeping script holds up its run.
- `runvil-plugin-std#3` — Delete can remove a folder made meanwhile.
- `runvil-plugin-std#4` — A text replace can lose another task's change.
- `runvil-plugin-web#1` — Page fetch returns a small piece of some pages.

## Points for you

- `runvil-harness#12`: the spec leaves the "several tool calls at once"
  setting out of what reaches the model server. **The owner's answer
  (2026-11-21):** taken to the spec side; the Gateway stays as it is, and
  ROADMAP-MENU.md lists it as an open spec question (feature 17).
- `runvil-gateway#20`: the spec keeps "not found" at the bare address for
  the first release; a page there is on its "later" list.
- `runvil#114` and `runvil#72`: the old team chose to break on old settings
  files; our contract (C-12.3) asks old files to keep working. **The
  owner's answer (2026-11-21):** agreed, old settings files keep working,
  as C-12.3 says (feature 4).
