# Rules for every session in gateway-v2

This repo is a clean-room rewrite of the Runvil Gateway. The owner is not a
developer: report briefly and in plain language. The current plan is
[PLAN.md](PLAN.md).

## What you may read
- Allowed: C:\Users\cleanroom\Documents\gateway-spec, this repo, the owner's
  design gist (https://gist.github.com/cprevatte/f57166942926204739650e1d0d6c20c8),
  Workshop's code (cppalliance/runvil-workshop), and, only where the spec
  says so (R-4, 2026-11-21): the Harness client and its tests (R-31 to
  R-33), the cloud model sheet's schema in cppalliance/runvil-cloud-providers
  (R-69) and the speech runtime's download (R-53). Other runvil repos only
  through their GitHub issues (below).
- GitHub access on this laptop is limited on purpose (the owner,
  2026-11-22): the cleanroom account reaches only gateway-spec and
  gateway-v2. Never ask the owner to sign GitHub in here (their normal
  account can see repos you must never read). Read the allowed repos above
  only where they can be read anonymously; where Workshop's code can't be,
  rely on COMPATIBILITY.md, and add anything you can't confirm to
  SPEC-QUESTIONS.md.
- Chromium's public source code (the owner's OK, 2026-11-19), only to
  solve the Chrome blank-password check in KNOWN-PROBLEMS.md.
- Brave Search API's public documentation pages that the spec links (the
  owner's OK, 2026-11-26, decision 512), only for the field names in
  Brave's search answers and error bodies; and Brave's one documentation
  page describing each web result's fields (the owner's OK, 2026-11-27,
  decision 531), only for the age and site-name field names.
- Cloudflare's public `cloudflared` release page and its quick-tunnel
  documentation (the owner's OK, 2026-11-27, decision 617), only for the
  download's file names, its published checksum and the line that reports
  the public address.
- whisper.cpp's public sample recording `samples/jfk.wav` (the owner's OK,
  2026-11-29, decision 625), from github.com/ggml-org/whisper.cpp at
  release b4938, for tests only: the real-speech check fetches it into a
  temporary folder that is deleted afterwards. Nothing else of that repo.
- llama.cpp's public header file `ggml-backend.h` (the owner's OK,
  2026-12-04), from github.com/ggml-org/llama.cpp at the release the
  Gateway uses, only for the functions the Vulkan reading (S-12.5) calls;
  and, only if that file does not name the Vulkan library's own entry
  function, that library's public header `ggml-vulkan.h`, for that one
  purpose (the owner's OK, 2026-12-04). Nothing else of llama.cpp's source.
- In the public repo github.com/cppalliance/tools-public, folder
  exhibits/what-to-steal, only these three reports (the owner's OK,
  2026-11-19): the UI-stack report, the single-crate SPA servers report and
  the server-delivered UI report. Not the outside projects they mention;
  never copy Workshop's code from them.
- Start fresh: do not read or use the existing Gateway
  (cppalliance/runvil-gateway): not its code, layout, settings files or
  conventions. Design everything new. To learn how Workshop connects, use
  COMPATIBILITY.md and Workshop's own code (cppalliance/runvil-workshop).
  If those leave a gap, stop and ask the owner; do not look at the old
  Gateway. A later sprint may compare against it, only when the owner says so.
- The one exception to start fresh (the owner, 2026-11-26; spec D-153,
  R-95): for dictation (feature 32) only, you may read and port exactly the
  paths listed in R-95, from cppalliance/runvil-gateway at commit
  52fd92dbf53d3f5f513ceb8cb05ddfd51de1688d, and nothing else from the old
  Gateway. Read nothing before dictation starts. When it starts, before
  reading any other file: list every file outside those paths that the
  R-95 code names or depends on, and ask the owner before reading any of
  them. Record every file read, with the commit, in OLD-GATEWAY-READS.md.
  The local copy of those files, C:\Users\cleanroom\Documents\old-gateway-r95,
  is kept (the owner, 2026-11-30): never delete it.
- GitHub issues (the owner's OK, 2026-11-21), to check old bugs against
  the new Gateway: the issues, open and closed, of cppalliance/runvil-gateway
  and of the other public cppalliance repos whose names start with "runvil"
  (not runvil-design). Read only what each bug was: its title, description
  and the comments describing the problem. Never open linked pull requests,
  commits, code or fixes, and never use the old Gateway's code; the
  start-fresh rule still applies. Skip anything about Unsloth Studio or a
  proof of concept. Never comment, react or open anything on any repo.
  A test made from an issue names the spec ID it checks and gives the
  issue's address in a comment (R-93). Where an issue expects something the
  documents describe differently, the documents win; where they say
  nothing, ask the owner and build nothing extra.
- Problems found in other things (Workshop, the cloud providers sheet,
  Runvil's docs and so on) go into REPORT-TO-OTHERS.md, one plain line
  each with what it affects, for the owner to pass on (the owner,
  2026-11-26). Never report them yourself.
- Never read: gateway-poc, Unsloth Studio's code, repos, install or data
  files, any assessment by Vinnie, the runvil-design repo, any `.unsloth` or
  `.studio_links` folder.

## What you must never do
- Open issues, pull requests or comments on any repo.
- Touch any installed Runvil, Gateway or Studio, or their folders, including
  the real ~/.runvil, the Workshop install and the Windows registry. The
  owner makes any change to the Workshop install by hand.
- Delete anything from the Hugging Face cache or from other apps' folders.
- Stop a process you did not start; stop processes by handle or pid, never
  by name. Ask the owner before restarting anything the owner is running.
- Search the whole computer or the whole home folder.
- Commit or push anywhere but cprevatte/gateway-v2. Commit and push there
  after each milestone.

## The spec
- Where documents disagree, DECISIONS.md wins; its priority order is
  compatibility (COMPATIBILITY.md) first, then SPEC.md and ENHANCEMENTS.md.
- The owner's standing rule, in the owner's words: "I want answers that match
  Studio, but I don't want to make design decisions that could be layered on
  later once the software is done, unless they are must-haves from Vinnie."
  You cannot read Studio: follow the spec. Anything extra goes on the
  "later" list, not into the code.
- When something is unclear or two documents disagree, stop and ask the
  owner in plain language. Neither side wins by default. Never edit the
  spec; when code and spec disagree, ask the owner.
- Required now in every feature, whatever stage it belongs to (spec R-7,
  D-108): blocking cross-site requests (S-3.18), saving settings files
  safely (S-2.33), and the time limits on requests and on calls to other
  servers (S-8.5, S-8.3, S-8.6 and each section's own limits).
- Linux (the owner's decision, 2026-12-04): Andrew is porting the Gateway
  to Linux on his own branch, and his sessions may do Linux work. This
  replaces "Linux waits until the owner talks to Andrew".
- The Gateway and Workshop run independently (the owner's principle,
  2026-11-22). Workshop always needs a Gateway, but the Gateway's life does
  not depend on Workshop's: exiting Workshop leaves the Gateway running,
  with its tray icon visible, except Workshop's File > Exit and "Quit Runvil
  and Gateway", which ask it to stop (spec D-142; the owner, 2026-11-26);
  otherwise the owner stops the Gateway from the tray. The
  Gateway can also run headless (no tray), and Workshop could use a
  different Gateway.
- The order of work is ROADMAP-ORDER.md (the owner's, 2026-11-21), until
  the spec side settles R-92 (SPEC-QUESTIONS.md).
- The code organization is the owner's to approve; changes to it go to the
  owner before any code. Exception (the owner, 2026-11-21): splitting files
  inside an existing area to stay under the 500-line limit needs no
  approval; just mention it in the summary. Ask first only for a new
  top-level area, or for moving code between areas.
- Stop and ask before going on if: the standing rule doesn't settle a
  decision; something could change the owner's own install, files or
  settings; a download is over 3 GB; or a helper is blocked or fails twice
  at the same thing.

## The page and the owner's mock
- The owner's rule (2026-11-21): the design mock (the gist above,
  promptforge_gateway_ui.html) doesn't cover every screen. Whenever a
  feature needs a screen, menu item or control that isn't in the mock,
  first make a simple sketch of it in the mock's style (a page the owner
  can open and click through), show it to the owner, and wait for the
  owner's OK before building that part of the page. Until then, build only
  the parts behind the scenes (routes, settings, checks, tests).

## Working routine
- Words (the owner's, 2026-11-21): a roadmap item (ROADMAP-MENU.md) is a
  "feature" (feature 4, feature 6), never a "chunk"; each day or night run
  is a "sprint", numbered from sprint 8 (the day run of 2026-11-21; that
  night's run is sprint 9).
- One conductor session leads. Helpers run one at a time and never start
  helpers of their own.
- A milestone is done only with passing tests and a short note of what the
  Gateway now does.
- After each milestone, a fresh helper that did not write the code reviews
  it and reports; it does not fix. Clear bugs are then fixed test-first.
- Quick tests and real-model tests never run at the same time.
- End with one plain-language summary for the owner.
- Milestones are numbered per sprint (the owner, 2026-11-22): sprint 12's
  are 12.1, 12.2, …; sprint 13's are 13.1, 13.2, …. Each says which feature
  it belongs to. Use the numbers in every update, in HANDOFF.md and in
  ROADMAP-ORDER.md. Never call a group of features a "batch": use the
  group's plain name.
- Every status report and summary ends with a short "Waiting for you"
  list (the owner, 2026-11-22): every question waiting on the owner, each
  in one plain line with the recommendation. If there are none, say
  "Nothing waiting for you."
- When a session passes 80% of its context (the owner, 2026-11-29; was
  70%), finish the current step, commit
  and push, and stop.

## Building
- Rust, edition 2024, toolchain pinned in rust-toolchain.toml.
- Every library (direct and indirect) uses only these licenses: BSL-1.0, MIT,
  MIT-0, Apache-2.0, Apache-2.0 WITH LLVM-exception, BSD-2-Clause,
  BSD-3-Clause, ISC, Zlib, MPL-2.0, Unicode-3.0, CDLA-Permissive-2.0,
  CC0-1.0, Unlicense, 0BSD. Never AGPL, GPL, LGPL, SSPL or non-commercial.
  Name each new library with its license and reason.
- Tools, not libraries (the owner's OK, 2026-11-19): npm and the installed
  Google Chrome may run on this laptop for building and testing the page,
  instead of Edge. Nothing from them may end up in the Gateway or its page;
  every library that does must still have one of the licenses above. Do not
  download browsers for the tests. If Chrome can't work for the browser
  tests, stop and tell the owner why. Playwright, a test tool, may carry
  bundled code under Blue Oak 1.0.0 and CC-BY-4.0 (the owner's OK,
  2026-11-19), as a tool only; nothing from it ships.
- Browser tests (the owner's order, 2026-11-21; KNOWN-PROBLEMS.md): full
  browser runs may run as needed, always one Chrome per run, with the alarm
  on; both stay in place for good. If the alarm ever goes off, stop all
  browser runs and tell the owner. Nothing else may start Chrome. The owner
  no longer checks the Security log per run.
- llama.cpp only from github.com/ggml-org/llama.cpp official releases; every
  download is checked against its published checksum.
- There is no CI for the MVP. Before every push, all of these pass on this
  laptop: cargo nextest run --locked --workspace --all-features; clippy with
  warnings denied; cargo fmt --all --check; cargo doc with -D warnings;
  cargo deny check; cargo test -p xtask; and the browser tests (web/,
  node test.ts --owner-approved; one Chrome, alarm on).
- No unwrap, expect, panic, todo or exit outside tests and main. Silence a
  lint only with #[expect(..., reason = "...")]. No Rust file over 500 lines.

## Tests
- Every S-, C- and E- ID has a test whose name starts with the ID (for
  example c3_4_launch_with_workshop_lock_held). IDs not built yet are in
  not-yet-built.txt. Lines go only as work is built; the list grows only
  when the spec adds IDs (record the new spec commit at its top). It is
  empty before the final
  release.
- Compatibility (C-) tests check the Gateway only from outside: they start
  the built executable and use only its routes, files and command line. The
  conformance crate never depends on the Gateway's own code. Exceptions,
  tested inside the code plus by hand: the tray, Launch at Login, and the
  installer's speech setting.
- Tests use only temporary folders, made per test and removed afterwards.
  A test that would touch real settings, model, run or log folders, the real
  Hugging Face cache, another app's folder or the Workshop install must fail
  outright.
- Tests must never cause a failed Windows sign-in or trigger Windows
  authentication in any way (the owner's rule, 2026-11-19, after sprint 4's
  browser tests locked the account; KNOWN-PROBLEMS.md). Before any test
  starts a program that might check the Windows password (a browser, for
  example), prove with the owner that it causes no failed sign-in (done for
  the browser tests: the 2026-11-20 7:51 AM check, KNOWN-PROBLEMS.md). Never
  change Windows settings (lockout rules, accounts, passwords, security
  policies) to get around this.
- Test downloads: at most 3 GB, only with at least 5 GB free, into a
  temporary folder that is deleted and checked to be gone.
- A test that fails once and then passes is not just rerun: record which
  test, what it printed and what else was running in the known-problems list.
