# Sprint 19 builds (2026-11-28): models and requests

Each finished piece gets a fresh release build (try it with
SWAP-IN-NEW-GATEWAY.cmd; go back with SWITCH-BACK-GATEWAY.cmd) and two lines
on what's new. Newest last.
- **19.1, feature 27 (Security extras): the wrong-key slow-down, and the public address unlocked.**
  Through the public address, 5 wrong keys from one address within 10 minutes lock it out for 1 minute, then 2, 4… up to 60 (even the right key waits); you can now turn the public address on in Settings > Security opened from the tray.
