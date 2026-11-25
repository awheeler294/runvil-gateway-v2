//! The owner's two swap files at the top of the repository,
//! `SWAP-IN-NEW-GATEWAY.cmd` and `SWITCH-BACK-GATEWAY.cmd` (PLAN.md, "Each
//! time the owner tries the new Gateway"). They wait only for a Gateway
//! running from Workshop's folder: the test Gateways, which run from this
//! repository's `target` folder under the same name, are not in the way and
//! must be left running (KNOWN-PROBLEMS.md, 2026-11-24's connection resets).
//! This module holds only their tests, run on stand-in folders.

#[cfg(test)]
#[path = "swap_scripts-tests.rs"]
mod tests;
