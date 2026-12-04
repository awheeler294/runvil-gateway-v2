# Plan: feature 13, graphics cards, memory and fitting (sprint 25)

Written 2026-12-04 by a planning helper, from the spec (section 12, S-11.4,
S-11.12, S-13.36 to S-13.40), CLAUDE.md, HELPER-RULES.md, ROADMAP-MENU.md,
ROADMAP-ORDER.md (the 2026-12-03 order change), not-yet-built.txt, the sprint
24 plans and the code. PLAN ONLY: nothing is built. (The file is named
PLAN-25-CARDS.md because PLAN-25.md already holds the sprint 14 plan for
feature 25, the Hugging Face token. Rename it if you prefer.)

## In short (for the owner)

When this sprint is done the Gateway knows every graphics card in the
computer, how much memory each has free, and what each model needs. A model
with no context set gets the largest context that fits the card, never less
than the spec's floor. A model that does not fit is started with a clear
warning instead of a crash. If the card runs out of memory while a model
starts, the Gateway tries again with safer settings, up to three times. You
can choose which cards a model uses and how it is shared between two cards.
Loading a second model checks whether the card has room next to the first and
unloads the right one if not. A new route, `POST /admin/estimate-memory`, and
`validate-model` both say "this fits" or "this does not" before anything
loads. The Settings page's System card and Discover's "fits" marks get real
numbers to use (the page parts themselves are feature 36's).

It also finishes the "partly built" lines of feature 11 that were waiting
for cards: the fit and estimate in `validate-model`, `co_residency`'s
refusal, `vram_gb`, `max_context` and the load report's `fit`, `gpus` and
`fit_retries`. It fixes old bug runvil#171 (a small model got a 4,096-token
context although it supports 32K, and Discover had called it a fit).

Size: the roadmap says 4 to 6 milestones; the spec is bigger, so this plan has
8 that must be done (25.1 to 25.8), 25.9 (the experimental planner, off by
default, QA priority low; can be cut or moved) and 25.10 (the real-model
check). Nothing needs a new top-level code area (see question 2).

This laptop has one 8.9 GB graphics card on Vulkan. The spec's own example
line (`Vulkan0: Intel(R) Arc(TM) 140V GPU (8GB) (9074 MiB, ...)`) looks like
this very card, which would be built-in graphics sharing the computer's
memory. The device list cannot say that (`integrated` stays null); only the
Vulkan reading of 25.2 can. So 25.2 decides which memory rule (S-12.26) this
laptop gets, and 25.10 must print what the reading found.

## Already built (no work)

S-12.1 (which build), S-12.6 and S-12.8 (cards from the device list, maker),
`GET /admin/system` with `gpus`, `gpu_backend`, `gpu_source` (only
`list-devices`/`none`) and `gpu_note`; `nvidia-smi`'s program lookup and the
generation and CUDA-version questions (S-13.5, `system/nvidia.rs`,
`system/hardware.rs`); `[local] vram_fraction`, `reserve_ram`,
`co_residency` read and checked; S-10.12 steps 1 and 2 and the pure plan
(`llama/loads/plan.rs`); the header reader's keys for S-9.16
(`library/gguf.rs`) and S-10.21's header-only size; `gpu_layers`, `-1`, the
`--fit on` default; the processor fallback without S-12.5's reading
(`llama/fallback/`); the fake model server's `--list-devices` control and the
fake graphics tool (`gateway-fakes`, `gpu_tool.rs`); the page's graphics
memory pill and System card (read the first card).

## Where the code goes (no new top-level area)

- `system/` (owner `Gate.system`): card tools, the Vulkan reading, live use.
- `llama/estimate/` (new, inside the `llama` area): header, memory
  arithmetic, usable memory, fits. Pure functions, no I/O but the file read.
- `llama/fit/` (new, inside `llama`): the plan, retries, offload planner.
- `llama/loads/` and `llama/models/`: room, holds, the load report.
- A model's plan (the card memory it holds, S-12.32) is kept in the model's
  entry, set only through `llama::models`'s own methods; `vram_gb` and the
  room check only read it. STATE-OWNERSHIP.md's `models`, `loads` and `system`
  rows are updated in 25.6 and 25.7 (`cargo test -p xtask` checks the lists).
- Any file over 500 lines is split inside its area and mentioned.

## Milestones

Each is one helper session, test-first, with a fresh reviewer after it.
"Inside" = tests next to the code; "outside" = `gateway-conformance` tests
that start the built program (no dependence on the Gateway's code).

**Order change (the owner, 2026-12-04, after a real load ran out of
graphics memory on this laptop's Intel Arc 140V, which shares the laptop's
memory):** the out-of-memory retry comes FIRST, as a new 25.0, before 25.1.
25.0 builds the parts of 25.8 that need no fitting: recognising an
out-of-memory end from the model server's last lines (the spec's two word
lists), starting again with the next safer step (one slot, flash attention
off, projector on the processor, `--fit off`, then the processor replay, in
S-13.37's order, at most 3 retries), `fit_retries` in the status, and the
D-122 message when no step is left. The steps that need 25.6's fitting
(dropping a card placement) and the rest of 25.8 (experts in memory, the
Windows warning) stay in 25.8. Everything else keeps its number and order.

### 25.1 Card tools and live use (feature 13)
- IDs: S-12.2 (the table of tools), S-12.3, S-12.4, S-12.7, S-12.9, S-12.10
  (`gpu_source` all five values, `gpu_note`), S-12.45, S-12.47. S-12.3's
  `CUDA_VISIBLE_DEVICES` rule. Finishes S-12.3 and S-12.10's "partly built".
- Does: `nvidia-smi` card list (the full query line, MiB parsing, `[N/A]`,
  exit 6, NPU rows, `RUNVIL_NVIDIA_SMI`, Windows install paths) and `amd-smi`
  (off on Windows unless `RUNVIL_ENABLE_AMD_SMI`, JSON shapes, units) with the
  fallback to the device list, run in order by build; every tool without a
  window, stdin closed, with its time limit. Detection stays shared and fresh
  for 5 s; a function to detect afresh for a load (S-12.9). `integrated` for AMD
  built-in graphics from the Vulkan reading (25.2) when known (proposed
  decision 1). Live busy percent, temperature and power per NVIDIA and AMD card
  in `/admin/system` (`null` for others), read in the same `nvidia-smi` or
  `amd-smi` call (proposed decision 2).
- Files: `system/cards.rs` (split: `cards/nvidia.rs`, `cards/amd.rs`,
  `cards/live.rs`), `system/nvidia.rs`, `system.rs`, `system/routes.rs`,
  generated docs and page types (new fields), `gateway-fakes` (a fake `amd-smi`
  like the existing fake `nvidia-smi`).
- Inside: parsers on fixed texts from the spec's rules (every odd line the
  spec names); tool order by build; failure reasons kept; no console window.
  Outside: `/admin/system` with the fake tools in a temp folder (cuda, rocm,
  none, failing first tool), CUDA_VISIBLE_DEVICES numeric and UUID.
- Risks: a real `amd-smi` can open a Windows permission prompt, so tests
  never run a real one and `RUNVIL_ENABLE_AMD_SMI` is never set outside the
  fake. No test runs a real `nvidia-smi` (the fake only). Linux and Apple
  paths are untestable here (see "Other hardware").

### 25.2 The Vulkan reading and the processor fallback's missing half
- IDs: S-12.5, S-12.2's Vulkan row, S-13.36, S-13.37 (stall replay and
  `none` starts on the processor), S-13.40 (`vulkan_startup_stall`,
  `vulkan_no_device`). Removes OVERNIGHT-DECISIONS 166's "counts as other".
- Does: asks llama.cpp's own `ggml-base` and `ggml-vulkan` libraries in the
  model server's folder for each device's free and total memory, description
  and "integrated GPU" type, in a separate process, 15 s limit, with the
  Windows error dialog for a failed library load turned off. Outcome
  `devices`/`none`/`timeout`/`crashed`/`error` kept for the fallback;
  failure or no device falls back to the device list. The fallback rule
  (`llama/fallback/when.rs`, `limits.rs`) starts using the outcome.
- Files: `system/vulkan.rs` plus a probe entry point (see question 1);
  `system/cards.rs`, `llama/fallback/*`, `not-yet-built.txt`.
- Inside: the probe's reader on canned output; outcomes to limits (W, T,
  the 1 MiB growth rule, 300 s, 60 and 180 s per GiB) and to replays.
  Outside: a fake probe (a small test program standing in for the library
  call) giving each outcome through `/admin/system` and the load report.
  The real libraries are only touched in 25.10.
- Risks: the highest in the sprint. It calls C functions in a graphics
  library (unsafe code, a new loading library, a hidden mode of the program);
  the spec does not name the functions. A crashing driver must never stop the
  Gateway (separate process). Question 1 must be answered first.

### 25.3 Choosing cards (feature 13)
- IDs: S-12.11 to S-12.17, S-12.48 (`split_mode`), S-9.17 (`gpus`,
  `tensor_split` no longer always null), S-9.20 (`invalid_gpus`, the two
  fields read), S-10.5, S-10.6, S-10.7 (cards compared), S-10.28
  (`invalid_gpus`), S-11.1, S-1.7, S-13.35, S-2.4 messages.
- Does: `gpus` and `tensor_split` (and `split_mode`) as keys of a
  `[[local_model]]` entry and as load route fields, remembered as S-10.6 says
  (`gpus: []` without `tensor_split` clears); the checks of S-12.12 (text
  exact) at start-up, staging and on the load, validate and estimate routes;
  S-12.13's checks against freshly detected cards; the launch options per
  build (`--device Vulkan<n>,...`, `CUDA_VISIBLE_DEVICES`, `HIP_VISIBLE_DEVICES`,
  `--split-mode layer|tensor`, `--tensor-split`, `CUDA_DEVICE_ORDER`), after
  the Gateway's and before `extra_args`; `reload_required` and a restart on
  other cards; a card removed since it was chosen fails the load 400
  `invalid_gpus` with state `failed`.
- Files: `settings/` (keys, checks), `llama/loads/body.rs`, `validate.rs`,
  `library/load_settings.rs`, `llama/options/` (new `cards.rs`),
  `llama/extra_args/values.rs` (`-ts`), docs, page types.
- Inside: every S-12.12/S-12.13 message; the option and environment strings
  per build against a table written from the spec; `reload_required`.
  Outside: through the fake model server's recorded command line and
  environment (cuda, rocm, vulkan, cpu builds, one and two cards) and the
  fake tools; the 400s.
- Risks: two cards cannot be tried here (tests stand in, see below);
  `split_mode tensor` has no checked effect except the option; the page's
  fields for it are feature 36's.

### 25.4 The header and the memory arithmetic (pure)
- IDs: S-12.18, S-12.20, S-12.21, S-12.22, S-12.23, S-12.24, S-12.25,
  S-12.28, S-12.50 (the parts whose features exist; helper-model decoding
  and similar wait for theirs).
- Does: the full GGUF header read of S-12.18 (every listed key; tensor list
  on request; the limits for damaged files; version 1 refused) in
  `library/gguf`, extended without changing what S-9.16 reads; the units of
  conversation memory, hybrid and other models, working memory, projector,
  adapters and helper parts, the card/computer split, `moe_offload_unpriced`.
  All numbers carry the spec's "Flag: only source is Studio" notes, so each
  constant is named in one place with that note (for the later legal check).
- Files: `library/gguf/*`, new `llama/estimate/{kv,compute,parts,split}.rs`
  and tests, a list of the flagged constants in LEGAL-LIST.md (the owner's
  list; mention only).
- Inside: headers built in the test from bytes (no model file): a dense
  model, a sliding-window one, latent attention, a hybrid, a mixture of
  experts, a split one, a damaged one; expected numbers worked out by hand
  from the spec's rules and written in the test. Outside: none (pure); the
  estimate route in 25.5 is where they show.
- Risks: arithmetic must follow the spec exactly (rounding to 256, 10% margin,
  `f16` pricing); mistakes show only against a real model (25.10). The
  adapter and helper file names need `extra_args` parsing the spec lists
  (`--lora-scaled` forms).

### 25.5 The estimate route, usable memory and "fits"
- IDs: S-12.19, S-12.26, S-12.27, S-12.29, S-12.30, S-12.31, S-12.51, S-12.9
  (the 5 s rule), S-9.20 and S-9.21 (`fits`, `estimate`), S-10.21 (the real
  estimate in the save check), S-9.2 (`max_context` from the estimate), S-12.12
  and S-12.13 on this route.
- Does: `POST /admin/estimate-memory` (by `model`, and by `repo` + `version`),
  every field and error of S-12.29 and S-12.30; settings read as they would
  reach the model server (`extra_args` first, last repeated option wins);
  usable memory per card with `vram_fraction` (own-memory and shared-memory
  formulas); `fits` (`gpu`, `partial`, `ram`, `no`) and `max_context`;
  `validate-model` gets real `fits` and `estimate`; the save-size check of
  S-10.21 switches to this estimate. S-12.51 (version not downloaded): the
  first part of the GGUF file is read through the Hugging Face routes' own
  client, 60 s limit, all `null` when unreachable. Drop it to the next
  sprint if time is short; nothing else needs it.
- Files: `llama/estimate/{usable,fits,route}.rs`, `library/` (version files
  on disk, projector pick, S-12.31), `llama/loads/validate.rs`,
  `llama/loads/saves.rs`, `hf/` (the header read), `tests/try-it-guard.test.ts`,
  generated docs and page types, `not-yet-built.txt`.
- Inside: usable-memory and fits tables (own memory and shared); route body
  checks and messages; the not-downloaded reasons. Outside: the route with a
  fake model file (a small GGUF written by the test) and the fake device
  list, all error codes, alias, online model, a keyless request; the version
  estimate beside a hand-made download record.
- Risks: this route is what Workshop and the page will call: field names and
  rounding must be exact. Browser tests that read `validate-model` (named in
  the helper's report) are run by the conductor.

### 25.6 Fitting a load (feature 13)
- IDs: S-12.33 to S-12.37, S-12.46, S-12.49, S-11.4 (fitting picks the
  context; "not-fitting" messages), S-11.6, S-11.7, S-11.12, S-11.13
  (fallbacks), S-11.10 (branches for a model wholly on a card), S-10.5 and
  S-10.25 (`fit`, `memory_warning` chain, `fit_retries` empty so far,
  `context`, `max_context`, `gpus`), S-10.29 (the difference from `"auto"`),
  S-9.2 (`max_context`), S-13.40 (`fit` null on the processor), S-1.7.
- Does: every load of a local model is fitted unless layers are set by hand,
  `gpu_layers` is -1 or it runs on the processor: cards detected afresh and
  narrowed to `gpus`; budget next to the loaded models less 320 MiB on
  cuda/rocm; with no context set, the largest multiple of 256 that fits,
  trying fewer slots, or the floor with `partial` and the spec's warning;
  with a context set, never shortened, the warning with the `q8_0` hint; the
  32,768 found-model text (D-122); the options `-c`, `--parallel`,
  `--n-gpu-layers all --fit off` placed as S-11.3 says. Fewest cards first
  (S-12.49). The AMD built-in graphics advice (S-12.46). Wholly-on-a-card
  options (`--threads 2` on Windows, `cache_ram` 0, `ctx_checkpoints` 0).
  A plan is never made (model server's own `--fit on`) when no card is left,
  the header or an adapter file cannot be read, or the budget is 0.
- Files: new `llama/fit/{plan,warning,options}.rs`, `llama/loads/body.rs`,
  `llama/loads.rs` (split as needed), `llama/models/{status,usage}.rs`
  (the plan kept in the entry), `llama/options/memory.rs`,
  `library/` (library row fields), STATE-OWNERSHIP.md.
- Inside: plan tables (floor, slots down to 1, the exact warnings), option
  order, the "no plan" cases. Outside: loads through the fake model server
  and fake device list: small and large models, set and unset context,
  runvil#171's case (a 32K-capable small model must not get 4,096; the test
  names S-12.34 and gives the issue's address, R-93), the report fields in
  `/admin/status` and the load route's answer, and a model that does not fit.
- Risks: large and central. It changes the options of every real load, so
  the whole `llama` and `models` conformance files are run. The Vulkan
  card may be shared-memory (see the top): budgets differ.

### 25.7 Room for several models (feature 13, finishing feature 11)
- IDs: S-12.32, S-10.12 steps 3 to 6 (`allow_partial_fit`, the shortfall,
  `always` refusal, `fit` unloading by least recent use), S-10.28
  (`co_residency_refused`, state back to `unloaded`), S-9.20 and S-9.21
  (`would_unload` with cards, 409), S-10.24 (`vram_gb`), S-10.7 (cards in
  `reload_required`), S-10.13 (embedding helper holds nothing), S-11.25
  (an entry's `vram_gb` holds nothing), S-13.35.
- Does: each running model holds the card memory its plan says (whole card
  part, or at most the budget when spread, split evenly over its cards);
  free memory next to loaded models per card (shared-memory cards keep the
  measured figure); the new model's need at its smallest planned size is
  checked against it; the refusal or unloading follows `co_residency`. Cases
  that cannot be measured (layers by hand, no card, model not on disk,
  unreadable header) do nothing, as the spec says. `validate-model` shows the
  same steps without doing them.
- Files: `llama/loads/plan.rs` (the pure rules take the memory facts),
  `room.rs`, `llama/models/room.rs`, `status.rs`, `validate.rs`; re-add the
  card reading removed in 24.3 as real code.
- Inside: the pure plan with every step and mode; the race tests of 24.3
  kept. Outside: two fake models on a fake card with different sizes under
  `off`, `fit` and `always`, validate against the real load's outcome.
- Risks: the removed 24.3 code showed how easy it is to leave a fake
  measure behind: nothing test-only reaches the program. A model that
  started on the card must be unloaded by the same rule everywhere
  (idle unload, profile loads, requests).

### 25.8 Out-of-memory retries, experts in memory, the Windows warning
- IDs: S-12.38, S-12.39 (`n_cpu_moe`, `expert_layer_count`), S-11.7
  (`n_cpu_moe` on the load route), S-11.8 (flash attention off gives `f16`),
  S-12.44, S-13.37 (the order: helper retry, plan retry, memory steps, then
  the processor replay), S-13.35, S-10.28, S-10.25 (`fit_retries`).
- Does: a start that ends out of memory (the spec's two word lists) is
  started again with the next safer step, at most 3 retries: drop the card
  placement or `--fit off`, one slot, flash attention off, projector on the
  processor; the D-122 message when no step is left; `n_cpu_moe` as a key and
  field with `--n-cpu-moe` after `--n-gpu-layers`; after a start on the card
  on Windows, the virtual-memory warning from the model server's private commit
  and the system's commit limit (Windows 10 1809 or later), thresholds 2,048
  and 4,096 MiB; nothing when unreadable.
- Files: `llama/fit/retry.rs`, `llama/loads.rs`, `llama/options/`,
  `llama/memory.rs` (the commit counters, `windows-sys`, as now), `settings/`.
- Inside: the out-of-memory test on the last lines of output; each step
  and its order; commit arithmetic on given numbers. Outside: a fake model
  server that prints a vendor error and exits for the first N starts (a
  new control, in `gateway-fakes`), checking the restart count, the options
  of each start and `fit_retries`; the 502 text.
- Risks: the fake must not become a copy of the Gateway's rules; the order
  of retries against S-15.25 and S-13.37 (helper and processor replay) needs
  care; S-15's helper parts are not built, so those links are left as
  documented stubs in `not-yet-built.txt`, not dead code.

### 25.9 The experimental offload planner (deferrable)
- IDs: S-12.40 to S-12.43, S-12.28. Off unless `RUNVIL_SMART_OFFLOAD`.
- Does: for a plan that is `partial`, keeps every layer on the card and moves
  only the experts (or feed-forward weights, then the output head) of as few
  whole blocks as possible to the computer's memory with `-ot` patterns,
  declining in every case S-12.40 and S-12.41 list; `offload_plan` in the load
  report; a plan that fails to start is dropped and the load goes on.
- Files: `llama/fit/offload/{layout,choose,cost,report}.rs`; `library/gguf`
  (tensor list). The blocks' choice and the slowdown figure are the builder's
  design (S-12.42, S-12.43): small and simple (proposed decision 5).
- Inside: only (no card holds a real model with experts here): layouts
  from hand-made tensor lists, declines, patterns, the cost growing with
  bytes moved and fewer threads. Outside: a launch through the fake with the
  variable set, the report, the retry.
- Risks: experimental, off by default, QA priority low; a mixture-of-experts
  model that exceeds this card is needed to try it for real. Recommendation:
  cut to the next sprint unless 25.1 to 25.8 finish early; its IDs stay in
  not-yet-built.txt.

### 25.10 Real-model check (runs alone, only when the conductor says)
- Prove once, as 24.8 did: llama.cpp's Vulkan release (b12503, 38 MB,
  checked against its published digest) and `Qwen3-1.7B-Q4_K_M.gguf` (1.28 GB,
  checked against Hugging Face's SHA-256), in one new `%TEMP%\rgw-real25`,
  about 1.3 GB (limit 3 GB; 5 GB free first; deleted and checked gone).
  New test-only `tests/models/real_fit.rs` in a `real` module, its own
  profile, never with quick tests.
- Checks: S-12.5's reading finds the card and says whether it is built-in
  (print it; this decides this laptop's budget rule); the device list and the
  reading agree on memory; `estimate-memory` against the memory the card
  really lost after the load (the list's free memory before and after),
  within a margin the test prints (recommend: report, do not fail, on the
  first run); a no-context load gets a planned context and `fit` `gpu`;
  `validate-model` says `fits`; a deliberately huge `parallel` or `-c` is
  tried to reach a real out-of-memory retry (`fit_retries`); if the driver
  simply allocates, record "not proven" in the note, never fake it.
- Not provable here: two cards, NVIDIA, AMD, the Windows commit warning only
  if the driver reserves little commit (record what was read).
- Risks: Vulkan on built-in graphics can stall or crash a driver; the
  processor fallback may fire (that is itself a result to note).

## What can only be tried on other hardware

Here: one Vulkan card, Windows, no `nvidia-smi` assumed, no `amd-smi`.
Tests stand in with: the fake graphics tools (`nvidia-smi`, `amd-smi`) with
canned JSON/CSV; the fake model server's device list, its recorded command
line and environment, and a new "out of memory for the first N starts"
control; a fake Vulkan probe; headers built from bytes. What this leaves
unproven until real machines (QA.md groups H, I, J, K, Q-52 to Q-69):
NVIDIA and AMD card reading and `CUDA_VISIBLE_DEVICES` effects (S-12.3,
S-12.4, S-12.15), AMD built-in graphics (S-12.45, S-12.46), two cards and
tensor splitting (S-12.16, S-12.17, S-12.48, S-12.49, S-12.32 across cards),
Apple Silicon (S-12.7), live use on real cards (S-12.47), the estimate's
accuracy on other models and the planner (S-12.40 to S-12.43). Each such line
stays "partly built: not tried on real hardware" in not-yet-built.txt, with
the QA item named, so none looks finished by mistake.

## Page parts needing a sketch

None is needed to build feature 13 (the roadmap and
`sketches/MISSING-FROM-MOCK.md` say nothing new on the page). For the list
only: (a) busy, temperature and power on the System card's GPU row
(S-12.47; the spec gives no page text, so build only the route unless you
ask for it); (b) several cards listed on the GPU row; (c) the `gpus`,
`tensor_split` and `split_mode` fields and the "does not fit" notes in a
model's settings (all feature 36's). Discover's and the Local page's "fits"
marks already follow S-20 and use 25.5's numbers when 36 reaches them.

## Dependencies and order

Needs only 12 (done). Order: 25.1, 25.2 (needs the answer to question 1; if
it is late, 25.3 and 25.4 can go first, they do not need it), 25.3, 25.4,
25.5 (needs 25.3, 25.4), 25.6 (needs 25.1 to 25.5), 25.7 (needs 25.6),
25.8 (needs 25.6), 25.9 (needs 25.6, 25.8), 25.10 last. Feature 20 and the
later feature 36 page parts depend on the report fields from 25.6 to 25.8.
S-12.24's adapters, projector and helper parts, S-12.50's helper decoding and
S-12.31's download records depend on features not built yet (14 to 22, 23);
the code prices what exists and the rest stays in not-yet-built.txt.

## Questions for the owner

1. The Vulkan reading (S-12.5) must call C functions in llama.cpp's own
   libraries, in a separate process, but the spec names no functions, and
   CLAUDE.md does not let helpers read llama.cpp's source. May the helper read
   llama.cpp's public `ggml-backend.h` (the file the spec itself cites)?
   Also: may the program run itself in a hidden "probe" mode, using one
   small loading library (`libloading`, ISC license)? Recommendation: yes
   to both; the hidden mode is not shown in `--help` and C- tests do not
   depend on it. Alternative: a second small program in the install, which
   is more files to ship.
2. Code organization: new folders `llama/estimate/` and `llama/fit/` inside
   the `llama` area, card tools inside `system/`, and no new top-level
   area. Recommendation: approve (splitting inside an area needs no
   approval; this is only named so you can say no).
3. Is the sprint's size acceptable: 8 must-do milestones, plus the planner
   (25.9) and the real-model check (25.10), against the roadmap's 4 to 6?
   Recommendation: do 25.1 to 25.8 and 25.10; leave 25.9 and S-12.51 for the
   sprint after if time runs short.

## Proposed decisions (easy to change)

1. AMD built-in graphics are marked `integrated` only when the Vulkan reading
   (or Metal) says so; the spec gives no other source. Otherwise `null`, as
   today. No name list.
2. Live card use is read in the same call as the card list, so it is as old
   as the 5-second detection, not read at every request.
3. `max_context` in the model list (S-9.2) comes from 25.5's estimate for a
   model on disk, `null` otherwise; it is not re-measured at each list call
   (uses the cached cards of at most 5 s).
4. The estimate for a model whose header lacks what S-12.22 needs says
   `kv_estimable: false` and 0 for the conversation memory, never an error.
5. The planner's block choice: fewest whole blocks, highest layer number
   first; cost model: bytes moved (experts counted by the share used per
   token) divided by a fixed memory speed, scaled by 8 / threads. Written
   as constants in one file.
6. A fitted load logs the plan and any warning at info/warn level, once.
7. Real-model margin in 25.10: the estimate and the measured card memory are
   printed, and the test fails only when the measured use is more than 25%
   above the estimate (the dangerous direction).
