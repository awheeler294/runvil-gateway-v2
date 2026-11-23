//! Settings, staging, applying and saved keys (feature 26; PLAN-26.md),
//! checked from outside, one module per part. In `config/saved_keys.rs`
//! (part 26a): a settings file with no key gets one of the Gateway's own,
//! saved encrypted and kept across restarts, a key written in the file
//! later wins, and saved keys that cannot be read never stop the start
//! (S-2.13 to S-2.15). Every Gateway runs in a temporary home, so
//! `secret.key` and `gateway.secrets.toml` land there.

#[cfg(test)]
#[path = "config/saved_keys.rs"]
mod saved_keys;
