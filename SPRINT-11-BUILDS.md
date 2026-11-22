# Sprint 11 builds (night of 2026-11-21)

Each finished feature gets a fresh release build (try it with
SWAP-IN-NEW-GATEWAY.cmd; go back with SWITCH-BACK-GATEWAY.cmd) and two lines
on what's new. Newest last.

- **11:49 PM, feature 9e (updating and switching llama.cpp while running).**
  The Gateway can now update llama.cpp, or switch to another build (for
  example processor only), while it runs, stopping models safely first.
  There is no button on the page yet (the sketch `sketches/llama-cpp.html` waits for your OK).
- **12:34 AM, feature 9f (llama.cpp release notes).** The Gateway can now
  list what each newer llama.cpp release changes, one line per release,
  with links only to GitHub. Nothing new to see on the page yet (same sketch).
- **1:25 AM, feature 9g; feature 9 is now finished.** If a model crashes the
  graphics driver on the automatic Vulkan build, the Gateway retries it once
  on the processor instead of failing. Nothing to click; it shows only in the log.
