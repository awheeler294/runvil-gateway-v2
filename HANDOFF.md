# Handoff: end of sprint 11 (2026-11-22, morning)

Read CLAUDE.md first. The order of work is [ROADMAP-ORDER.md](ROADMAP-ORDER.md).
This is sprint 11, an overnight run on its own until about 7 AM. The
owner's instructions for the night are copied below; follow them exactly.

## The owner's instructions for sprint 11 (copied, 2026-11-21 evening)

- Conductor session; helpers one at a time; helpers never start their own.
- The list, in order: (1) finish feature 9 (done); (2) the model-handling
  group, in ROADMAP-ORDER.md's order of that night: features 22, 10, 11,
  12, 13, 23, as far as you
  get; (3) any feature that adds something to the page that isn't in the
  mock: write the sketch in the mock's style and build only the parts
  behind the scenes; the owner reviews sketches in the morning.
- Every feature: the usual routine (tests, behavior note, fresh-helper
  review, test-first fixes, commit and push), and a fresh release build
  with a two-line note when it's finished (notes go in SPRINT-11-BUILDS.md).
- Decisions while the owner sleeps: if within the spec and easy to change
  later, take the recommendation, write it in OVERNIGHT-DECISIONS.md, keep
  going. Hard stops: anything touching Windows settings, accounts, any
  install or the .runvil folder; the alarm going off; a license not on the
  allowed list; a download over 3 GB; a conflict with COMPATIBILITY.md;
  failing twice at the same thing. For these, skip that item, write it
  down, continue with whatever else you can.
- Past 50% of context: write HANDOFF.md, commit, push, start a fresh
  session from HANDOFF.md. Stop starting new features at 6 AM.
- By 7 AM: the final release build, and one short plain-language summary:
  what got done, decisions to look at, sketches waiting, anything skipped
  and why, any test that failed only sometimes, and a short checklist for
  the owner that uses no command line and no typed web addresses.

## Done so far in sprint 11 (all pushed, every check passing)

- Owner's answers recorded: building llama.cpp from source stays skipped
  (SPEC-QUESTIONS.md row 16); decision 196 confirmed.
- **Feature 9 finished:** 9e (update and switch while running), 9f (the
  release-notes route; pages of 25 because a real page of 100 is 7.3 MB),
  9g (processor fallback). PLAN-9.md "Done: 9e/9f/9g".
- **Feature 22 planned** (PLAN-22.md, ten parts 22a to 22j) and **22a
  built** (protected places, network scan folders, the safeguard covering
  other apps' folders). PLAN-22.md "Done: 22a".
- `url` updated to 2.5.9 for a security advisory published tonight
  (decision 234).
- Decisions 200 to 234 in OVERNIGHT-DECISIONS.md. For the owner in
  particular: 204, 214, 221 (shorter load limits on the automatic Vulkan
  build, per the spec), 226 (folder browser and network drives), 227
  (repeated text in one message), 233.
- Sketches written (for the owner's morning review, listed at the end of
  SPRINT-11-BUILDS.md): `sketches/llama-cpp.html`,
  `sketches/models-on-computer.html` (covers all three page pieces
  feature 22 needs: Show in Explorer, caches and Clear, model folders).
- KNOWN-PROBLEMS.md: two sprint-11 entries (a test marked LEAK once; a new
  fallback test that failed once on timing, fixed).
- Release builds made after each part; the latest is from 2:18 AM.

## Done after 2:20 AM (same session: the app would not start a new one
without the owner there, decision 235)

- Feature 22 parts **22b** (Hugging Face cache, read only), **22c** (hidden
  helper models, files put in by hand, cache copies, loading found
  models), **22d** (LM Studio, Ollama, Hermes; Ollama loads through hard
  links in the Gateway's own folder), **22e** (scan folders, `--scan-dir`),
  **22g** ("Show in Explorer" and the model-path route). Each built,
  reviewed, fixed test-first and pushed. PLAN-22.md "Done: 22b" to
  "Done: 22g". Decisions 235 to 279. Spec questions 17 and 18 added.
- CHECKLIST-SPRINT-11.md written for the owner.

## Next (sprint 12)

1. The owner's answers on the sketches and the decisions marked "For the
   owner" (OVERNIGHT-DECISIONS.md 204, 214, 221, 226, 227, 237, 254, 261,
   263, 271; 233 is a known gap).
2. Feature 22's remaining parts, in PLAN-22.md's order: **22f** (Remove
   from disk, the rest; S-19.43 and orphans), **22h** (suggested folders and
   the folder browser; its outside tests wait for decision 226), **22i**
   (cache sizes), **22j** (Clear; decision 224). Also S-19.19 (with
   feature 23) and S-19.41 (slow scan folders; decision 270).
3. Then the owner's new order of 2026-11-22 (ROADMAP-ORDER.md): the
   "what old settings need" group (the parts of 10 and 12 that old
   settings files rely on), then the "online models" group, then "local
   model extras" (the rest of 10, 11, 12, then 13 and 23), each feature
   with a planning helper first.
4. Page work for features 9 and 22 only after the owner's OK on
   `sketches/llama-cpp.html` and `sketches/models-on-computer.html`.

## How the conductor works (keep doing this)

- Helper briefs (see this sprint's pattern): read CLAUDE.md first; the
  plan part and spec IDs; test-first with ID names; inside plus outside
  tests; proposed decisions in the report, never edits to
  OVERNIGHT-DECISIONS.md; hard stops reported, not done; foreground only;
  filtered nextest under ~3 minutes; remove `%TEMP%\rgw-*`; no PowerShell
  text replaces; no Python; never the .cmd files, the release exe, Chrome
  or browser tests; no commit or push; finishing checks are clippy -D
  warnings (also `cargo clippy -p gateway --release --all-features -- -D
  warnings`, which caught unfulfilled `expect(dead_code)` in 22a), fmt,
  doc -D warnings, `cargo test -p xtask`, the crate's nextest in pieces,
  the related conformance files; append "Done: <part>" to the plan.
- Review briefs: a fresh helper, edits nothing, numbered findings with
  file:line, scenario and severity; special checks for any decision that
  departs from the plan or spec. Clear bugs and spec mismatches go back
  to the build helper to fix test-first; owner-level questions become
  decisions marked "For the owner".
- The pre-push hook tests the WORKING FOLDER: start the next helper with
  "read and plan only until you receive 'push done'", then push, then send
  "push done".
- `git push` runs everything (~6 minutes, browser tests included, one
  Chrome, alarm on). Then `cargo build --release --locked -p gateway --bin
  runvil-gateway`.
- `cargo deny` can fail on a newly published advisory: update only that
  library to the fixed version if its license stays on the allowed list,
  and record a decision.
- A test that fails once then passes goes in KNOWN-PROBLEMS.md (test, what
  it printed, what else was running).
- Never run SWAP-IN-NEW-GATEWAY.cmd / SWITCH-BACK-GATEWAY.cmd or the
  release exe. Python is not installed; use node with a heredoc for
  scripted edits.

## Waiting for the owner (older, unchanged from sprint 10)

- LATER.md's "also check the pinned digest": drop it? (decision 173)
- The four answers from sprint 10's evening (decisions 161 to 164) are
  recorded but not built; build them only when the owner says.
- SPEC-QUESTIONS.md rows 1, 2, 5, 9 to 16 are open for the spec side.
