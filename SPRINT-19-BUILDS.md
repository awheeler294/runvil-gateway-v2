# Sprint 19 builds (2026-11-28): models and requests

Each finished piece gets a fresh release build (try it with
SWAP-IN-NEW-GATEWAY.cmd; go back with SWITCH-BACK-GATEWAY.cmd) and two lines
on what's new. Newest last.
- **19.1, feature 27 (Security extras): the wrong-key slow-down, and the public address unlocked.**
  Through the public address, 5 wrong keys from one address within 10 minutes lock it out for 1 minute, then 2, 4… up to 60 (even the right key waits); you can now turn the public address on in Settings > Security opened from the tray.
- **19.2, features 4 and 23 (llama.cpp downloads): the llama.cpp download tightened like Cloudflare's.**
  The model server program now comes only over https from GitHub's own addresses, with at most 5 redirects, and still checked against its published checksum; the test-only address switch works only on this computer.
- **19.3, feature 12 (load settings): a model's extra options and environment reach its model server.**
  A model's `extra_args` now go last on the model server's command line (and win over the Gateway's own options), and its `env` settings are passed to it; their values never show in the log's debug output.
