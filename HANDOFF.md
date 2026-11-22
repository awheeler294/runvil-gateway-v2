# Handoff: sprint 11, middle of the night (2026-11-22, 2:20 AM)

Read CLAUDE.md first. The order of work is [ROADMAP-ORDER.md](ROADMAP-ORDER.md).
This is sprint 11, an overnight run on its own until about 7 AM. The
owner's instructions for the night are copied below; follow them exactly.

## The owner's instructions for sprint 11 (copied, 2026-11-21 evening)

- Conductor session; helpers one at a time; helpers never start their own.
- The list, in order: (1) finish feature 9 (done); (2) batch 2 in
  ROADMAP-ORDER.md's order: features 22, 10, 11, 12, 13, 23, as far as you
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

## Next

1. Feature 22, parts **22b** onward, in PLAN-22.md's order (22b: the disk
   update and the Hugging Face cache). Each part: build helper -> fresh
   review helper -> fixes by the build helper (SendMessage to resume it)
   -> commit -> push -> release build -> note in SPRINT-11-BUILDS.md.
   22h's outside tests wait for the owner (decision 226).
2. Then features 10, 11, 12, 13, 23 as time allows (each needs a planning
   helper first, writing PLAN-<n>.md, like PLAN-22.md). Check
   ROADMAP-ORDER.md's "Before 12" question (trying a failed `--help` read
   again, LATER.md): take the safe reading and record it.
3. No new feature after 6 AM. By 7 AM: final release build, the summary,
   and CHECKLIST-SPRINT-11.md (no command line, no typed addresses; e.g.
   double-click SWAP-IN-NEW-GATEWAY.cmd, open Settings from the tray,
   open each sketch by double-clicking it in File Explorer).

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
