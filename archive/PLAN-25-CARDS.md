# Plan: feature 13, graphics cards, memory and fitting (sprint 25)

Written 2026-12-04 by a planning helper, from the spec (section 12, S-11.4,
S-11.12, S-13.36 to S-13.40), `AGENTS.md`, `process.md`, `clean-room.md`,
`archive/ROADMAP-MENU.md`, `archive/ROADMAP-ORDER.md` (the 2026-12-03 order
change), `not-yet-built.txt`, the sprint 24 plans in `archive/` and the code.
**Reviewed and changed 2026-12-04 by a Fable review session** (see "What
the review changed"). **Refreshed 2026-12-21 for the current tree and the
conductor's Linux machine** (see "Refresh 2026-12-21"). PLAN ONLY: nothing
of sprint 25 is built. (The file is named PLAN-25-CARDS.md because
`archive/PLAN-25.md` already holds the sprint 14 plan for feature 25, the
Hugging Face token.)

## Refresh 2026-12-21 (conductor on this Linux machine)

Since the plan was written, the repository changed shape and the conductor
session runs on this Linux machine, not the owner's Windows laptop. The
milestone numbers, scope and order below are unchanged; this section says
what a conductor needs to know first.

**Repository changes since 2026-12-04.**

- Phase 0 to Phase 5 split the workspace into crates (`a80d9ee` to
  `812cfd3`), and Linux parity L1 to L6 landed (`c8dfb74` to `22ebfd4`).
- `HELPER-RULES.md` and `STATE-OWNERSHIP.md` (with xtask's ownership check)
  were retired in `812cfd3`. The rules for helpers are now `AGENTS.md`,
  `process.md`, `clean-room.md` and the crate-local `AGENTS.md` files
  (`crates/gateway/AGENTS.md`, `crates/gateway-conformance/AGENTS.md`,
  `crates/gateway-fakes/AGENTS.md`, `crates/gateway-secrets/AGENTS.md`,
  `crates/gateway-speech/AGENTS.md`, `crates/swap-installer/AGENTS.md`).
  Give every helper those paths first; there is no `HELPER-RULES.md` to
  hand over.
- Root `CLAUDE.md` is only a pointer to `AGENTS.md`. The owner's source
  grants (`ggml-backend.h`, `ggml-vulkan.h`) are recorded in
  `clean-room.md`; the hidden probe mode is recorded in this plan and in
  `archive/HANDOFF.md`.
- The 500-line file caps and split micro-modules were removed in Phase 0
  (`f1642f8`); the tree is more consolidated now (`llama/loads.rs`,
  `llama/models.rs`). Follow the current module style: cohesive private
  modules, a narrow flat `pub use` facade, `pub(in crate::<area>)` where
  the area needs it. The paths below are updated to the current tree; the
  exact private module split inside an area is the builder's choice.
- Roadmaps, plans and handoff documents are under `archive/`.
- `cargo xtask docs` refreshes `docs/openapi.json` and the generated page
  types `web/src/types/{api,operations,routes}.ts`; route descriptions need
  example bodies in the `examples/` folder beside each area's `routes.rs`.

**Conductor machine: this Linux machine, not the owner's Windows laptop.**
`uname` reports Linux x86_64 (`andrew-pangolin`). It has an AMD integrated
GPU ("Lucienne", `/sys/class/drm/card1`, PCI vendor `0x1002`), Mesa's RADV
Vulkan ICD, Chromium and Node; there is no NVIDIA GPU and no `nvidia-smi`,
`rocminfo` or `vulkaninfo` on `PATH`. The 2026-12-04 out-of-memory load
that motivated 25.0, and the "this laptop" remarks kept below, happened on
the owner's Windows machine: one 8.9 GB Intel Arc 140V sharing 16 GB.
Read those remarks as describing the owner's-laptop target, not this
machine's hardware:

- The canonical checks are the same (`AGENTS.md`, `process.md`); the Linux
  test suite and Linux CI jobs are enabled. The `pre-push` hook ends with
  the guarded browser tests (`node test.ts --owner-approved`); only the
  owner starts those with that command, and no other Playwright command
  may run.
- 25.2's real check and 25.10 run on the machine the conductor has. On
  this machine use llama.cpp's Linux Vulkan release asset (the conformance
  fake names `llama-b12503-bin-ubuntu-vulkan-x64.tar.gz`; the Windows build
  is the owner's-laptop asset), checked against its published digest, in a
  per-test temporary folder under the system temp dir (never `%TEMP%`),
  deleted and checked gone. Results that need Windows (the Windows commit
  warning in 25.8, Windows tool install paths, the owner's Intel Arc
  reading) stay unproven here and are recorded as such in
  `not-yet-built.txt` and the handoff, never faked.
- Real-model tests (`cargo nextest run --profile real`) run alone, one at
  a time, with their `RUNVIL_GATEWAY_TEST_*` variables given to the test
  runner; the existing `real` tests do not download and use their own
  temporary homes. The fast suite and the real suite never run together.
- Working routine is unchanged: one conductor leads, helpers run one at a
  time, each milestone is test-first and gets a fresh reviewer that did
  not write the code.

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

**What it will not do (the spec's rule: S-11.4, S-12.35, D-104, D-122).** A
context that is set is never shortened, and a model found on disk with no
entry always loads with 32,768 tokens. So the load that failed on 2026-12-04
(Qwen3-4B, 40k context, memory short) would most likely still fail after
this sprint while memory is that short. What changes: the Gateway tries the
safer settings first, says plainly why it failed, and `validate-model` and
the estimate say "does not fit" beforehand. A model whose entry leaves the
context out gets a context that fits (25.6): that is the real cure, not the
retry (25.0).

Size: the roadmap says 4 to 6 milestones; the spec is bigger. This plan
builds 25.0 to 25.8 and 25.10 (the real-model check). 25.9 is now a "can
wait" list: the experimental planner and six small extras (see 25.9). 25.8
is small after the review.

The failure that shapes this sprint happened on the owner's Windows laptop:
one 8.9 GB graphics card on Vulkan, an Intel Arc 140V that shares the
laptop's 16 GB. The device list cannot say a card is built-in (`integrated`
stays null); only the Vulkan reading of 25.2 can. If the reading cannot say
it either, the Gateway would budget that card as if it had 8.9 GB of its
own and call models a fit that then run out of memory: the very failure of
2026-12-04. So 25.2 ends with a small real check on the machine the
conductor runs (on this Linux machine, its AMD integrated card; see
"Refresh 2026-12-21"), and the builder stops and tells the owner if the
answer is "unknown".

## What the review changed (2026-12-04)

1. **25.0's retry order was wrong.** The plan put `--fit off` after the
   other steps; the spec (S-12.38) puts it first. 25.0 is now written out
   as a full milestone, in the spec's order.
2. **The Vulkan reading gets a real check straight after 25.2** (a 38 MB
   download, no model), not only at the very end. It is the riskiest piece
   and everything on the owner's laptop depends on its answer.
3. **Six small extras move to the "can wait" list (25.9)** with the
   planner. The old Gateway had none of them; five cannot be tried on this
   laptop; four have no wording, field names or formulas in the spec, so
   building them would mean inventing (SPEC-QUESTIONS row 91). The owner's
   OK, 2026-12-04.
4. **Parts that belong to features not built yet are named and left out**
   (the plan contradicted itself): the projector's memory waits for feature
   19, adapters and helper models for feature 20, download records for 23.
5. **25.8 shrinks.** Dropping "every layer on the card" after an
   out-of-memory start moves into 25.6, where that placement is built, so
   no build ever has the placement without its retry.
6. **The NVIDIA and AMD tool reading (25.1) moves to just before the final
   check.** Nothing on the owner's laptop depends on it, so if the sprint
   runs short, what slips is what cannot be tried here anyway (the owner's
   OK, 2026-12-04).
7. The owner's answers are recorded; `libloading` is already one of the
   Gateway's libraries, so the probe adds no new library.

## Already built (no work)

S-12.1 (which build), S-12.6 and S-12.8 (cards from the device list, maker),
`GET /admin/system` with `gpus`, `gpu_backend`, `gpu_source` (only
`list-devices`/`none`) and `gpu_note` (report in
`crates/gateway-platform/src/system.rs`, route in
`crates/gateway/src/system/routes.rs`); `nvidia-smi`'s program lookup and the
generation and CUDA-version questions (S-13.5,
`crates/gateway-platform/src/system/nvidia.rs`,
`crates/gateway-platform/src/system/hardware.rs`); `[local] vram_fraction`,
`reserve_ram`, `co_residency` read and checked; S-10.12 steps 1 and 2 and
the pure plan (`crates/gateway/src/llama/loads/idle.rs`: `Rules`, `next`,
`would_unload`, with `idle-plan-tests.rs`); the header reader's keys for
S-9.16 (`crates/gateway-library/src/gguf.rs`) and S-10.21's header-only
size; `gpu_layers`, `-1`, the `--fit on` default; the processor fallback
without S-12.5's reading (`crates/gateway-llama/src/fallback.rs`); the fake
model server's `--list-devices` control
(`crates/gateway-fakes/src/llama/control.rs`) and the fake graphics tool
(`crates/gateway-fakes/src/gpu_tool.rs`,
`crates/gateway-fakes/src/bin/fake-gpu-tool.rs`); the page's graphics
memory pill and System card (read the first card).

## Where the code goes (no new top-level crate or area)

Current workspace DAG (checked by `cargo xtask tidy`): Layer 0
`gateway-platform`, `gateway-providers`; Layer 1 `gateway-secrets`,
`gateway-speech`, `gateway-hf`, `gateway-llama` (depends only on
`gateway-platform`); Layer 2 `gateway-library` (depends only on
`gateway-platform` and `gateway-hf`); binary shell `gateway`; black-box
`gateway-conformance` and `gateway-fakes`; tooling `xtask`,
`swap-installer`.

- Hardware probing, cards and the Vulkan reading: `gateway-platform`'s
  private `system` submodules (`crates/gateway-platform/src/system.rs`,
  `system/cards.rs`, `system/nvidia.rs`, `system/hardware.rs`,
  `system/machine/*`, new `system/vulkan*`), exposed through its flat
  `lib.rs` facade. The HTTP route stays in the binary shell
  (`crates/gateway/src/system/routes.rs`).
- Pure llama.cpp rules (option building, retries, fitting arithmetic,
  estimate arithmetic, pure room rules): `gateway-llama` (`options.rs` plus
  private `options/` submodules, new private `estimate/` and `fit/`,
  `fallback.rs`, `extra_args.rs`), exposed through its flat `pub use`
  facade in `lib.rs`. This crate is Layer 1: it must not depend on
  `gateway-library` or `gateway`, or use axum/settings/`AppState`. Pass
  GGUF header facts across the boundary as plain values; parsing stays in
  `gateway-library`, and the binary shell maps between them.
- GGUF header read: `crates/gateway-library/src/gguf.rs` (keep the
  `parse_header`/`GgufHeader` flat facade; private submodules if it grows).
- Runtime state, load orchestration and routes: binary shell `gateway`'s
  `crates/gateway/src/llama/` (`load.rs`, `loads.rs` + private `loads/`
  submodules `idle.rs`/`routes.rs`/`saves.rs`, `models.rs` + private
  `models/` submodules `list.rs`/`routes.rs`, `routes.rs`), library adapter
  `crates/gateway/src/library.rs` + `library/routes.rs`, and settings keys
  and checks in `crates/gateway/src/settings/` (`keys.rs`, `rules.rs`,
  `model.rs`, `checks-tests.rs`, `stage/`, `view/`).
- A model's plan (the card memory it holds, S-12.32) is kept in the model's
  entry in `crates/gateway/src/llama/models.rs`, set only through `Models`'
  own methods; `vram_gb` and the room check only read it. There is no
  `STATE-OWNERSHIP.md` or xtask ownership table any more (retired in
  `812cfd3`); keep the `AGENTS.md` invariants: private internal modules, a
  narrow flat facade, stateful handles with private fields, secrets
  redacted, and no axum/linkme/`AppState` in library crates.
- New folders inside an existing area need no owner approval; a new
  top-level area or moving code between areas does (`process.md`).
- No 500-line file cap or split micro-module rule (removed in `f1642f8`);
  prefer cohesive private submodules over micro-files.

## Milestones

Each is one helper session, test-first, with a fresh reviewer after it.
"Inside" = tests next to the code; "outside" = `gateway-conformance` tests
that start the built program (no dependence on the Gateway's code).

**Order of work: 25.0, 25.2, 25.3, 25.4, 25.5, 25.6, 25.7, 25.8, 25.1,
25.10.** The numbers stay as they were.

### 25.0 The out-of-memory retry (feature 13; first, the owner, 2026-12-04)
- Why first: on 2026-12-04 a real load ran out of graphics memory on this
  laptop. See "What it will not do" above: this is the safety net and the
  plain message, not the cure.
- IDs: S-12.38 (the parts below), S-11.8 (a retry turning flash attention
  off gives `f16`), S-12.37 and S-10.25 (`fit_retries`), S-10.28 (the 502),
  S-13.37 (these retries come before the processor replay).
- Does: a start counts as out of memory when the model server exits during
  the load and one of its last lines (lower-cased) holds a word from each of
  the spec's two lists. It is started again with the next step that
  applies, each keeping the earlier ones, at most 3 retries (4 starts), in
  the spec's order: (1) `--fit off` (`fit_off`) when the model server's own
  fitting was on; (2) `--parallel 1` (`one_slot`) with more than one slot;
  (3) `--flash-attn off` (`flash_attention_off`), a quantized value format
  then given as `f16`. Any other failure, or no step left: 502
  `model_load_failed` with the last output; for a model found on disk at
  32,768 tokens, the D-122 sentence first. `fit_retries` in the load route's
  answer and `/admin/status`.
- Not in 25.0: step 1's other half (`fit_on`, dropping "every layer on the
  card") comes with 25.6; step 4 (the projector on the processor) waits for
  feature 19, since no projector reaches the model server yet; the retry
  without a helper model (S-15.25) waits for feature 20. Each stays as a
  line in `not-yet-built.txt`, not as dead code.
- Files: new `crates/gateway-llama/src/fit/retry.rs` (exported through
  `gateway-llama/src/lib.rs`; option effects in
  `crates/gateway-llama/src/options.rs`), `crates/gateway/src/llama/loads.rs`
  (split into private submodules if natural),
  `crates/gateway/src/llama/models.rs` (the report fields; split
  `models/status.rs` or similar if natural), `crates/gateway-fakes/src/llama/control.rs`
  and `run.rs` (a new control: print a vendor error and exit for the first
  N starts), docs and page types via `cargo xtask docs` (`docs/openapi.json`,
  `web/src/types/{api,operations,routes}.ts`; example bodies in
  `crates/gateway/src/llama/loads/examples/` and
  `crates/gateway/src/progress/examples/`), `not-yet-built.txt`.
- Inside: the word test (a word from one list alone is not out of memory);
  each step, its order and when it does not apply. Outside: the fake failing
  the first 1, 2, 3 and 4 starts: the number of starts, the options of each
  start, `fit_retries`, the 502 text with and without the D-122 sentence; a
  failure that is not out of memory is not retried; a cancel between starts
  ends the load; the busy message stays one task (24.7).
- Risks: the fake must not become a copy of the Gateway's rules. The spec
  does not say what a step does when `extra_args` already set the same
  option (they win, S-11.3): build the step as written and add a
  SPEC-QUESTIONS row, do not guess further. Each start keeps its own time
  limits (S-1.11), so a failing load can take up to four times as long.

### 25.1 Card tools: `nvidia-smi` and `amd-smi` (feature 13; built late)
- IDs: S-12.2 (the table of tools), S-12.3, S-12.4, S-12.7, S-12.10
  (`gpu_source` all five values, `gpu_note`). S-12.3's
  `CUDA_VISIBLE_DEVICES` rule. Finishes S-12.3 and S-12.10's "partly built".
- Does: `nvidia-smi` card list (the full query line, MiB parsing, `[N/A]`,
  exit 6, NPU rows, `RUNVIL_NVIDIA_SMI`, Windows install paths) and `amd-smi`
  (off on Windows unless `RUNVIL_ENABLE_AMD_SMI`, JSON shapes, units) with the
  fallback to the device list, run in order by build; every tool without a
  window, stdin closed, with its time limit; the Metal device as one Apple
  card (S-12.7).
- Files: `crates/gateway-platform/src/system/cards.rs` (split into private
  `cards/nvidia.rs`, `cards/amd.rs` if natural),
  `crates/gateway-platform/src/system/nvidia.rs`,
  `crates/gateway-platform/src/system.rs` (facade and report), route
  `crates/gateway/src/system/routes.rs`, and
  `crates/gateway-fakes/src/gpu_tool.rs` +
  `crates/gateway-fakes/src/bin/fake-gpu-tool.rs` (a fake `amd-smi` like the
  existing fake `nvidia-smi`; outside tests in
  `crates/gateway-conformance/tests/system.rs`).
- Inside: parsers on fixed texts from the spec's rules (every odd line the
  spec names); tool order by build; failure reasons kept; no console window.
  Outside: `/admin/system` with the fake tools in a temp folder (cuda, rocm,
  none, failing first tool), CUDA_VISIBLE_DEVICES numeric and UUID.
- Risks: a real `amd-smi` can open a Windows permission prompt, so tests
  never run a real one and `RUNVIL_ENABLE_AMD_SMI` is never set outside the
  fake. No test runs a real `nvidia-smi` (the fake only). Neither real tool
  is installed on this Linux machine; Apple paths are untestable here (see
  "Other hardware").

### 25.2 The Vulkan reading and the processor fallback's missing half
- IDs: S-12.5, S-12.2's Vulkan row, S-12.9 (detecting afresh for a load;
  the 5-second rule), S-12.45 (a built-in chip of any maker is `integrated`
  when the reading says so; nothing more is built for it), S-13.36, S-13.37
  (stall replay and `none` starts on the processor), S-13.40
  (`vulkan_startup_stall`, `vulkan_no_device`). Removes OVERNIGHT-DECISIONS
  166's "counts as other".
- The owner's answers (2026-12-04): a helper may read llama.cpp's public
  `ggml-backend.h`, only for the functions this reading calls (recorded in
  `clean-room.md`); the program may run itself in a hidden "probe" mode,
  not shown in `--help`, and C- tests do not depend on it (recorded in this
  plan and `archive/HANDOFF.md`). `libloading` (ISC) is already one of the
  Gateway's libraries (used by `gateway-speech`; add the workspace
  dependency to the owning crate, no new library).
- Does: asks llama.cpp's own `ggml-base` and `ggml-vulkan` libraries in the
  model server's folder for each device's free and total memory, description
  and "integrated GPU" type, in a separate process, 15 s limit, with the
  Windows error dialog for a failed library load turned off. Outcome
  `devices`/`none`/`timeout`/`crashed`/`error` kept for the fallback;
  failure or no device falls back to the device list. The fallback rule
  (`crates/gateway-llama/src/fallback.rs`, where the when/limits rules now
  live inline, with `fallback-when-tests.rs`/`fallback-limits-tests.rs`)
  starts using the outcome.
- Kept small: all the unsafe code in one short file (the workspace denies
  unsafe code, so it carries `#[expect(unsafe_code, reason = "...")]`); the
  probe prints one line per device and exits; the Gateway only reads text.
  The probe is started like every other tool (no window, stdin closed,
  stopped by handle at 15 s).
- Files: `crates/gateway-platform/src/system/vulkan.rs` (the reader),
  private `crates/gateway-platform/src/system/vulkan/probe.rs` (the hidden
  library call; add its path to `UNSAFE_ALLOWED` in
  `crates/xtask/src/checks.rs`, with `// SAFETY:` and
  `#[expect(unsafe_code, reason = "...")]`), hidden switch in
  `crates/gateway/src/startup/cli.rs` (not shown in `--help`) with
  dispatch in `crates/gateway/src/main.rs`,
  `crates/gateway-platform/src/system/cards.rs`,
  `crates/gateway-llama/src/fallback.rs`, a fake probe program under
  `crates/gateway-fakes/src/bin/` (tests pass its path to the Gateway),
  `not-yet-built.txt`.
- Inside: the probe's reader on canned output; outcomes to limits (W, T,
  the 1 MiB growth rule, 300 s, 60 and 180 s per GiB) and to replays.
  Outside: a fake probe (a small test program standing in for the library
  call) giving each outcome through `/admin/system` and the load report.
- **Real check straight after 25.2 (runs alone, when the conductor says):**
  llama.cpp's Vulkan release only for the machine running it (on this
  Linux machine `llama-b12503-bin-ubuntu-vulkan-x64.tar.gz`; on the owner's
  Windows laptop the Windows zip, 38 MB), checked against its published
  digest, in a new per-test temporary folder under the system temp dir,
  deleted and checked gone; no model. It prints what the reading found: the
  card, free and total memory, and whether it is built-in. On this machine
  the card is the AMD integrated "Lucienne" (`0x1002:0x164c`, RADV); on the
  owner's laptop it is the 8.9 GB Intel Arc 140V. **If built-in comes back
  "unknown", stop and tell the owner** before 25.5 and 25.6: the spec gives
  no other way to know, and the budget would be wrong for that machine.
  Record which machine each result came from; a result on one does not
  prove the other.
- Risks: the highest in the sprint. It calls C functions in a graphics
  library. A crashing driver must never stop the Gateway (separate
  process). `ggml-backend.h` may not name the Vulkan library's own entry
  function, which is declared in that library's own header: if so the helper
  may read `ggml-vulkan.h` too, for that one purpose (the owner's OK,
  2026-12-04, in `clean-room.md`), and says so in its report. The
  Vulkan library needs the base library from the same folder: the probe must
  load them from that folder only, never from `PATH`.

### 25.3 Choosing cards (feature 13)
- IDs: S-12.11 to S-12.17, S-9.17 (`gpus`, `tensor_split` no longer always
  null), S-9.20 (`invalid_gpus`, the two fields read), S-10.5, S-10.6,
  S-10.7 (cards compared), S-10.28 (`invalid_gpus`), S-11.1, S-1.7, S-13.35,
  S-13.39 (a change of cards forgets the fallback), S-2.4 messages.
- Does: `gpus` and `tensor_split` as keys of a `[[local_model]]` entry and
  as load route fields, remembered as S-10.6 says (`gpus: []` without
  `tensor_split` clears); the checks of S-12.12 (text exact) at start-up,
  staging and on the load and validate routes; S-12.13's checks against
  freshly detected cards; the launch options per build (`--device
  Vulkan<n>,...`, `CUDA_VISIBLE_DEVICES`, `HIP_VISIBLE_DEVICES`,
  `--tensor-split`, `CUDA_DEVICE_ORDER`), after the Gateway's and before
  `extra_args`; `reload_required` and a restart on other cards; a card
  removed since it was chosen fails the load 400 `invalid_gpus` with state
  `failed`.
- Files: `crates/gateway/src/settings/` (`keys.rs`, `rules.rs`,
  `model.rs`, `stage/`, `view/`, plus `settings/checks-tests.rs`),
  `crates/gateway/src/llama/loads.rs` and `loads/routes.rs` (load body and
  validate), `crates/gateway-library/src/lib.rs` (`LoadSettings`, around
  line 1173; split if natural), `crates/gateway-llama/src/options.rs` +
  private `options/cards.rs`, `crates/gateway-llama/src/extra_args.rs`
  (`-ts`), docs and page types (`cargo xtask docs`).
- Inside: every S-12.12/S-12.13 message; the option and environment strings
  per build against a table written from the spec; `reload_required`.
  Outside: through the fake model server's recorded command line and
  environment (cuda, rocm, vulkan, cpu builds, one and two cards, all from
  the fake device list); the 400s.
- Risks: two cards cannot be tried here (tests stand in, see below); the
  page's fields for it are feature 36's.

### 25.4 The header and the memory arithmetic (pure)
- IDs: S-12.18, S-12.20, S-12.21, S-12.22, S-12.23, S-12.25, S-12.28.
- Does: the full GGUF header read of S-12.18 (every listed key; the limits
  for damaged files; version 1 refused) in `crates/gateway-library/src/gguf.rs`,
  extended without changing what S-9.16 reads; the units of conversation
  memory, hybrid and other models, working memory, the card/computer split,
  `moe_offload_unpriced`. All numbers carry the spec's "Flag: only source
  is Studio" notes, so each constant is named in one place with that note
  (for the later legal check).
- Not here: the tensor list (only the planner needs it, 25.9); S-12.24's
  projector (feature 19), adapters and helper model (feature 20), also when
  named in `extra_args`: until then the estimate counts none of them and
  `not-yet-built.txt` says so; S-12.50 (no formulas in the spec, 25.9).
- Files: `crates/gateway-library/src/gguf.rs` (private `gguf/` submodules
  if natural); new `crates/gateway-llama/src/estimate/{kv,compute,split}.rs`
  and tests, exported through `gateway-llama/src/lib.rs`. The arithmetic
  lives in Layer 1 (`gateway-llama`) and must not depend on
  `gateway-library`; take header facts as plain input and map from
  `GgufHeader` in the binary shell. A list of the flagged constants in
  `LEGAL-LIST.md` (the owner's list; mention only).
- Inside: headers built in the test from bytes (no model file): a dense
  model, a sliding-window one, latent attention, a hybrid, a mixture of
  experts, a split one, a damaged one; expected numbers worked out by hand
  from the spec's rules and written in the test. Outside: none (pure); the
  estimate route in 25.5 is where they show.
- Risks: arithmetic must follow the spec exactly (rounding to 256, 10% margin,
  `f16` pricing); mistakes show only against a real model (25.10).

### 25.5 The estimate route, usable memory and "fits"
- IDs: S-12.19, S-12.26, S-12.27, S-12.29, S-12.30, S-12.31 (the projector
  found by name; nothing is priced until feature 19, and the download
  record's part waits for feature 23), S-12.9 (the 5 s rule), S-9.20 and
  S-9.21 (`fits`, `estimate`), S-10.21 (the real estimate in the save
  check), S-9.2 (`max_context` from the estimate), S-12.12 and S-12.13 on
  this route.
- Does: `POST /admin/estimate-memory` (by `model`, and by `repo` + `version`
  for a version on disk), every field and error of S-12.29 and S-12.30;
  settings read as they would reach the model server (`extra_args` first,
  last repeated option wins); usable memory per card with `vram_fraction`
  (own-memory and shared-memory formulas); `fits` (`gpu`, `partial`, `ram`,
  `no`) and `max_context`; `validate-model` gets real `fits` and `estimate`;
  the save-size check of S-10.21 switches to this estimate.
- Files: `crates/gateway-llama/src/estimate/{usable,fits}.rs` (pure),
  `crates/gateway/src/llama/estimate/` or `loads/routes.rs` for
  `POST /admin/estimate-memory` (with example bodies beside the route),
  `crates/gateway-library/src/{found.rs,target.rs,lib.rs}` (version files
  on disk), `crates/gateway/src/llama/loads.rs` + `loads/routes.rs`
  (`validate-model`), `crates/gateway/src/llama/loads/saves.rs` (save-size
  check), `web/tests/try-it-guard.test.ts`, generated `docs/openapi.json`
  and `web/src/types/{api,operations,routes}.ts` (`cargo xtask docs`),
  `not-yet-built.txt`.
- Inside: usable-memory and fits tables (own memory and shared); route body
  checks and messages; the not-downloaded reasons. Outside: the route with a
  fake model file (a small GGUF written by the test) and the fake device
  list, all error codes, alias, online model, a keyless request; the version
  estimate for files on disk.
- Risks: this route is what Workshop and the page will call: field names and
  rounding must be exact. Browser tests that read `validate-model` (named in
  the helper's report) are run by the conductor.

### 25.6 Fitting a load (feature 13)
- IDs: S-12.33 to S-12.37, S-12.38's `fit_on` step, S-11.4 (fitting picks
  the context; "not-fitting" messages), S-11.6, S-11.7, S-11.12, S-11.13
  (fallbacks), S-11.10 (branches for a model wholly on a card), S-10.5 and
  S-10.25 (`fit`, `memory_warning` chain, `context`, `max_context`, `gpus`),
  S-10.29 (the difference from `"auto"`), S-9.2 (`max_context`), S-13.38
  (the replay leaves out "every layer on the card"), S-13.40 (`fit` null on
  the processor), S-1.7.
- Does: every load of a local model is fitted unless layers are set by hand,
  `gpu_layers` is -1 or it runs on the processor: cards detected afresh and
  narrowed to `gpus`; budget next to the loaded models less 320 MiB on
  cuda/rocm; with no context set, the largest multiple of 256 that fits,
  trying fewer slots, or the floor with `partial` and the spec's warning;
  with a context set, never shortened, the warning with the `q8_0` hint; the
  32,768 found-model text (D-122); the options `-c`, `--parallel`,
  `--n-gpu-layers all --fit off` placed as S-11.3 says. Wholly-on-a-card
  options (`--threads 2` on Windows, `cache_ram` 0, `ctx_checkpoints` 0).
  A plan is never made (model server's own `--fit on`) when no card is left,
  the header cannot be read, or the budget is 0. A start with every layer
  on the card that runs out of memory drops that placement first (`fit_on`,
  25.0's retries then go on in order).
- Files: new `crates/gateway-llama/src/fit/{plan,warning,options}.rs` and
  `fit/retry.rs` (exported through `gateway-llama/src/lib.rs`),
  `crates/gateway/src/llama/loads.rs` and `loads/routes.rs` (split into
  private submodules if natural), `crates/gateway/src/llama/models.rs`
  (the plan kept in the model's state entry; split `models/status.rs`/
  `models/usage.rs` if natural), `crates/gateway-llama/src/options.rs`
  (memory-related options already live there; `options/memory-tests.rs`
  exists; add `options/memory.rs` if natural),
  `crates/gateway/src/library.rs` / `crates/gateway-library/src/lib.rs`
  (library row fields), docs and page types. There is no
  `STATE-OWNERSHIP.md` to update (retired in `812cfd3`).
- Inside: plan tables (floor, slots down to 1, the exact warnings), option
  order, the "no plan" cases. Outside: loads through the fake model server
  and fake device list: small and large models, set and unset context,
  runvil#171's case (a 32K-capable small model must not get 4,096; the test
  names S-12.34 and gives the issue's address, R-93), the report fields in
  `/admin/status` and the load route's answer, a model that does not fit,
  and an out-of-memory first start dropping the placement.
- Risks: large and central. It changes the options of every real load, so
  the whole `llama` and `models` conformance files are run. The owner's
  laptop card shares memory (and this machine's integrated AMD card does
  too); 25.2's real check decides per machine, and budgets use that rule.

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
- Files: pure room rules currently in
  `crates/gateway/src/llama/loads/idle.rs` (`Rules`, `next`,
  `would_unload`) and `Models::room_slots` in
  `crates/gateway/src/llama/models.rs`, with `loads/idle-plan-tests.rs`,
  `loads/idle-room-tests.rs` and `models-room-tests.rs`; extend them with
  memory facts (move pure parts into `crates/gateway-llama/src/fit/room.rs`
  or similar if they need no gateway types), plus `loads.rs` /
  `loads/idle.rs` (`make_room`) and `loads.rs` (`validate`); re-add the card
  reading removed in 24.3 as real code.
- Inside: the pure plan with every step and mode; the race tests of 24.3
  kept. Outside: two fake models on a fake card with different sizes under
  `off`, `fit` and `always`, validate against the real load's outcome.
- Risks: the removed 24.3 code showed how easy it is to leave a fake
  measure behind: nothing test-only reaches the program. A model that
  started on the card must be unloaded by the same rule everywhere
  (idle unload, profile loads, requests).

### 25.8 Experts in memory and the Windows warning (small)
- IDs: S-12.39 (`n_cpu_moe`, `expert_layer_count`), S-11.7 (`n_cpu_moe` on
  the load route), S-12.44, S-12.37 (those two report fields and the
  warning's place in the chain).
- Does: `n_cpu_moe` as a key and field with `--n-cpu-moe` after
  `--n-gpu-layers` (only with layers set by hand); after a start on the card
  on Windows, the virtual-memory warning from the model server's private
  commit and the system's commit limit (Windows 10 1809 or later),
  thresholds 2,048 and 4,096 MiB; nothing when unreadable.
- Files: `crates/gateway-llama/src/options.rs` (`--n-cpu-moe`),
  `crates/gateway-platform/src/system/machine/windows.rs` (the Windows
  commit counters via `windows-sys`; `GlobalMemoryStatusEx` there already
  gives RAM), `crates/gateway/src/settings/` (key and checks),
  `crates/gateway/src/llama/loads.rs` (load body and report fields). Note:
  `crates/gateway/src/llama/memory.rs` no longer exists — Phase 0 removed
  it and its resident-memory function became
  `gateway_platform::child_resident_bytes`.
- Inside: the option's number (leading dense layers); commit arithmetic on
  given numbers. Outside: the option and report fields through the fake;
  the key's checks and messages.
- Risks: small. The Windows commit warning is Windows-only and cannot be
  proven on this Linux machine; 25.10 records what was read where it
  applies.

### 25.9 Can wait (not built this sprint; all stay in not-yet-built.txt)
Recommended by the builder and the review; the owner's OK for all of it,
2026-12-04. None is needed by anything else in the sprint.
- (a) **The experimental offload planner** (S-12.40 to S-12.43, with the
  header's tensor list). Off unless `RUNVIL_SMART_OFFLOAD`, QA priority
  low; it declines on cards that share memory, so it would never run on
  the owner's laptop or on this machine's integrated AMD card. When built:
  `crates/gateway-llama/src/fit/offload/`, inside tests from hand-made
  tensor lists, proposed decision 5.
- (b) **Live card use** (S-12.47): NVIDIA and AMD only; the spec names no
  field names.
- (c) **Advice for AMD built-in graphics** (S-12.46): the spec gives no
  wording.
- (d) **Splitting by tensors**, `split_mode` (S-12.48): needs two cards;
  the spec does not say how the estimate counts it.
- (e) **The fewest cards that fit** (S-12.49): changes nothing with one
  card.
- (f) **More of the estimate** (S-12.50): the spec gives no formulas.
- (g) **An estimate before downloading** (S-12.51): the only one that
  could be tried here; it makes the estimate route call Hugging Face.
  Fits better beside downloads (sprint 27).
Waiting for their own features, not for a decision: the projector's memory
and retry step (feature 19), adapters, helper models and the retry without
a helper (feature 20), the download record's projector (feature 23).

### 25.10 Real-model check (runs alone, only when the conductor says)
- Prove once, as 24.8 did: llama.cpp's Vulkan release (b12503; on this
  Linux machine `llama-b12503-bin-ubuntu-vulkan-x64.tar.gz`; on the owner's
  Windows laptop the Windows zip, 38 MB; whichever the run uses, checked
  against its published digest) and `Qwen3-1.7B-Q4_K_M.gguf` (1.28 GB,
  checked against Hugging Face's SHA-256), in one new per-test temporary
  folder under the system temp dir (not `%TEMP%`), about 1.3 GB (limit
  3 GB; 5 GB free first; deleted and checked gone). New test-only
  `crates/gateway-conformance/tests/models/real_fit.rs` in the existing
  `real` module (wired with `#[path = "real_fit.rs"] mod fit;` in
  `tests/models/real.rs`), its own profile, never with quick tests; the
  runner sets its `RUNVIL_GATEWAY_TEST_*` variables.
- Checks: the reading still finds the card as in 25.2's real check; the
  device list and the reading agree on memory; `estimate-memory` against
  the memory the card really lost after the load (the list's free memory
  before and after), within a margin the test prints (proposed decision 7);
  a no-context load gets a planned context and `fit` `gpu`;
  `validate-model` says `fits`; a deliberately huge `parallel` or `-c` is
  tried to reach a real out-of-memory retry (`fit_retries`); if the driver
  simply allocates, record "not proven" in the note, never fake it. Record
  which machine ran it (this Linux machine's AMD integrated card, or the
  owner's Windows laptop with the Intel Arc 140V).
- S-12.14 on the real card: a real load with `gpus` set to the detected
  Vulkan card's index starts successfully with the expected
  `--device Vulkan<n>` option (the `<n>` the reading detected), alongside
  the checks above; record which machine ran it (this Linux machine's AMD
  integrated card, or the owner's Windows laptop with the Intel Arc 140V).
- Not provable here (on this Linux machine): two cards, NVIDIA, the real
  `nvidia-smi`/`amd-smi` tools, the Windows commit warning (Windows-only;
  record it if the owner's laptop reserves little commit), and the owner's
  Intel Arc reading unless run on that laptop.
- Risks: Vulkan on built-in graphics can stall or crash a driver; the
  processor fallback may fire (that is itself a result to note).

## What can only be tried on other hardware

"Here" means this conductor's Linux machine (or the owner's Windows laptop
if a check is run there): one Vulkan card (AMD integrated "Lucienne" on
this machine; an Intel Arc 140V on the owner's laptop), Linux, with no
`nvidia-smi` or `amd-smi` installed. Tests stand in with: the fake graphics
tool (`fake-gpu-tool`, extended with `amd-smi`) with canned JSON/CSV; the
fake model server's device list, its recorded command line and environment,
and a new "out of memory for the first N starts" control; a fake Vulkan
probe; headers built from bytes. What this leaves unproven until real
machines (QA.md groups H, I, J, K, Q-52 to Q-69): NVIDIA card reading and
`CUDA_VISIBLE_DEVICES` effects (S-12.3, S-12.4, S-12.15), real `nvidia-smi`
and `amd-smi` reading, two cards (S-12.16, S-12.17, S-12.32 across cards),
Apple Silicon (S-12.7), the Windows commit warning, the owner's Intel Arc
reading, and the estimate's accuracy on other models. Each such line stays
"partly built: not tried on real hardware" in not-yet-built.txt, with the
QA item named, so none looks finished by mistake.

## Page parts needing a sketch

None is needed to build feature 13 (the roadmap and
`sketches/MISSING-FROM-MOCK.md` say nothing new on the page). For the list
only: (a) several cards listed on the System card's GPU row; (b) the `gpus`
and `tensor_split` fields and the "does not fit" notes in a model's
settings (all feature 36's). Discover's and the Local page's "fits" marks
already follow S-20 and use 25.5's numbers when 36 reaches them.

## Dependencies

Needs only 12 (done). 25.0 needs nothing. 25.2 needs nothing (its real
check comes straight after it). 25.3 and 25.4 need nothing; 25.5 needs
25.2, 25.3 and 25.4; 25.6 needs 25.0 and 25.5; 25.7 and 25.8 need 25.6;
25.1 needs 25.2 (the shared detection); 25.10 last. Feature 20 and the
later feature 36 page parts depend on the report fields from 25.6 to 25.8.

## Questions for the owner

Answered (2026-12-04): a helper may read llama.cpp's public
`ggml-backend.h`; the program may use a hidden "probe" mode. New folders
inside the `llama` area need no approval. The source grants are recorded in
`clean-room.md`; the hidden probe mode is recorded in this plan and
`archive/HANDOFF.md`.

Also answered (the owner, 2026-12-04, "yes to all three"):
1. The six small extras (25.9, b to g) wait with the planner; they are not
   built this sprint.
2. If `ggml-backend.h` does not name the Vulkan library's own entry
   function, the helper may also read that library's public header,
   `ggml-vulkan.h`, for that one purpose.
3. The NVIDIA and AMD tool reading (25.1) is built after 25.8, just before
   the final check.

Conductor machine (2026-12-21): a conductor session runs on this Linux
machine, not the owner's Windows laptop; see "Refresh 2026-12-21".

Open: only the owner's go-ahead to start building.

## Proposed decisions (easy to change)

1. A built-in chip is marked `integrated` only when the Vulkan reading (or
   Metal) says so; the spec gives no other source. Otherwise `null`, as
   today. No name list.
2. Until features 19 and 20, the estimate counts no projector, adapter or
   helper model, also when `extra_args` name one; `adapters_unsized` is
   `false`, `draft_bytes` 0, `draft_path` and `projector_bytes` `null`.
3. `max_context` in the model list (S-9.2) comes from 25.5's estimate for a
   model on disk, `null` otherwise; it is not re-measured at each list call
   (uses the cached cards of at most 5 s).
4. The estimate for a model whose header lacks what S-12.22 needs says
   `kv_estimable: false` and 0 for the conversation memory, never an error.
5. (For 25.9a, when built.) The planner's block choice: fewest whole
   blocks, highest layer number first; cost model: bytes moved (experts
   counted by the share used per token) divided by a fixed memory speed,
   scaled by 8 / threads. Written as constants in one file.
6. A fitted load logs the plan and any warning at info/warn level, once.
7. Real-model margin in 25.10: the estimate and the measured card memory are
   printed, and the test fails only when the measured use is more than 25%
   above the estimate (the dangerous direction).
