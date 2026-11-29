//! Keeping a model in the computer's memory (S-11.10): `[local]
//! pin_in_memory` and `reserve_ram` ([`Hold`], S-2.23) and the model's
//! `memory_mapping` decide how its file is held, in S-11.10's order:
//!
//! - **`pin_in_memory` and `reserve_ram` both `true`:** the memory options
//!   ([`MEMORY`]) are taken out of `extra_args`, `--load-mode` and `-lm`
//!   with their value; then `--load-mode mmap+mlock` when the build's help
//!   lists `--load-mode`, else `--mlock` when the help was read, else
//!   nothing (S-11.13). `memory_mapping` is not used.
//! - **`reserve_ram = false`:** `--mlock`, `--no-mmap`, `--no-direct-io`,
//!   and `--load-mode` or `-lm` with `none`, `mlock` or `mmap+mlock`, are
//!   taken out of `extra_args`, and a `memory_mapping` of `none`, `mlock`
//!   or `mmap-mlock` is not used; any other applies as below.
//! - **Otherwise, `memory_mapping`:** `auto` gives nothing; any other value
//!   `--load-mode <value>` (`mmap-mlock` written `mmap+mlock`, `direct-io`
//!   written `dio`) when the build's help lists `--load-mode` or could not
//!   be read; on a build without it, `none` gives `--no-mmap`, `mlock`
//!   `--no-mmap --mlock`, `mmap-mlock` `--mlock`, and `mmap` and
//!   `direct-io` nothing. As for the Gateway's other options (S-11.3),
//!   these are left out when `extra_args` still set any memory option;
//!   theirs are kept.
//! - **Environment:** while `pin_in_memory` is `true` or `reserve_ram` is
//!   `false`, the memory variables ([`VARIABLES`]) inherited from the
//!   Gateway's environment are removed from the model server's; the
//!   model's `env` still sets them (S-11.23).
//!
//! Options are read as S-11.15 reads them (the name before any `=`, `_`
//! read as `-` in `--` names); a `--load-mode` or `-lm` without an attached
//! value takes the next item as its value, as the model server reads it.
//! S-11.10's branches for a model wholly on a card of its own (S-11.12)
//! need section 12's plan, which the MVP does not make (feature 13), so no
//! model is one yet.

use std::ffi::OsString;

use crate::llama::extra_args::{last_use, read_option};
use crate::llama::help::{Help, Listed};
use crate::settings::Hold;

/// The memory options: S-11.10 takes these out of `extra_args` for a
/// pinned model, in its words: "`--mlock`, `--no-mmap`, `--mmap`,
/// `--direct-io`, `-dio`, `--no-direct-io`, and `--load-mode` or `-lm`
/// with its value, are taken out of `extra_args`".
const MEMORY: &[&str] = &[
    "--mlock",
    "--no-mmap",
    "--mmap",
    "--direct-io",
    "-dio",
    "--no-direct-io",
    "--load-mode",
    "-lm",
];

/// The memory options that take a value.
const LOAD_MODE: &[&str] = &["--load-mode", "-lm"];

/// The memory variables S-11.10 removes from the inherited environment.
const VARIABLES: [&str; 6] = [
    "LLAMA_ARG_MLOCK",
    "LLAMA_ARG_MMAP",
    "LLAMA_ARG_NO_MMAP",
    "LLAMA_ARG_LOAD_MODE",
    "LLAMA_ARG_DIO",
    "LLAMA_ARG_DIRECT_IO",
];

/// How a load holds its model file in memory.
#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Held {
    /// The model's `extra_args`, without the options S-11.10 takes out.
    pub(super) extra_args: Vec<String>,
    /// The Gateway's own memory options.
    pub(super) args: Vec<OsString>,
    /// The inherited variables removed from the model server's
    /// environment.
    pub(super) removed_env: Vec<OsString>,
}

/// S-11.10 for a model with `extra_args` and `memory_mapping` (read by
/// [`crate::settings::LocalModel::memory_mapping`]: `None` for `auto`),
/// held as `hold` says, with the build's help `help`.
pub(super) fn held(
    extra_args: &[String],
    hold: Hold,
    memory_mapping: Option<&'static str>,
    help: &Help,
) -> Held {
    // "While `pin_in_memory` is `true` or `reserve_ram` is `false`, the
    // variables ... inherited from the Gateway's own environment are
    // removed from the model server's" (S-11.10).
    let removed_env = if hold.pin_in_memory || !hold.reserve_ram {
        VARIABLES.iter().map(OsString::from).collect()
    } else {
        Vec::new()
    };
    if hold.pin_in_memory && hold.reserve_ram {
        let args = match help.option("--load-mode") {
            Listed::Yes { .. } => vec!["--load-mode".into(), "mmap+mlock".into()],
            Listed::No => vec!["--mlock".into()],
            Listed::Unknown => Vec::new(),
        };
        return Held {
            extra_args: without(extra_args, |name, _| MEMORY.contains(&name)),
            args,
            removed_env,
        };
    }
    let (extra_args, memory_mapping) = if hold.reserve_ram {
        (extra_args.to_vec(), memory_mapping)
    } else {
        // "`--mlock`, `--no-mmap`, `--no-direct-io`, and `--load-mode` or
        // `-lm` with `none`, `mlock` or `mmap+mlock`, are taken out of
        // `extra_args`, and a `memory_mapping` of `none`, `mlock` or
        // `mmap-mlock` is not used" (S-11.10, `reserve_ram = false`).
        let kept = without(extra_args, |name, value| {
            matches!(name, "--mlock" | "--no-mmap" | "--no-direct-io")
                || (LOAD_MODE.contains(&name)
                    && value.is_some_and(|value| {
                        let value = value.trim().to_ascii_lowercase();
                        matches!(value.as_str(), "none" | "mlock" | "mmap+mlock")
                    }))
        });
        let mapping =
            memory_mapping.filter(|mapping| !matches!(*mapping, "none" | "mlock" | "mmap-mlock"));
        (kept, mapping)
    };
    let given = last_use(&extra_args, MEMORY).is_some();
    let args = match memory_mapping {
        Some(mapping) if !given => mapped(mapping, help),
        _ => Vec::new(),
    };
    Held {
        extra_args,
        args,
        removed_env,
    }
}

/// The options of the `memory_mapping` value `mapping` (not `auto`).
fn mapped(mapping: &str, help: &Help) -> Vec<OsString> {
    if !matches!(help.option("--load-mode"), Listed::No) {
        let mode = match mapping {
            "mmap-mlock" => "mmap+mlock",
            "direct-io" => "dio",
            other => other,
        };
        return vec!["--load-mode".into(), mode.into()];
    }
    let words: &[&str] = match mapping {
        "none" => &["--no-mmap"],
        "mlock" => &["--no-mmap", "--mlock"],
        "mmap-mlock" => &["--mlock"],
        _ => &[],
    };
    words.iter().map(OsString::from).collect()
}

/// `list` without the options `drop` picks, given each option's name and,
/// for `--load-mode` and `-lm`, its value: the attached one, or the next
/// item, which the model server reads as its value even when it starts
/// with `-` (DECISIONS.md D-149); a dropped one goes with that value.
fn without(list: &[String], drop: impl Fn(&str, Option<&str>) -> bool) -> Vec<String> {
    let mut kept = Vec::with_capacity(list.len());
    let mut items = list.iter().peekable();
    while let Some(item) = items.next() {
        let Some((name, attached)) = read_option(item) else {
            kept.push(item.clone());
            continue;
        };
        let takes_value = LOAD_MODE.contains(&name.as_str());
        let value = if takes_value {
            attached.or_else(|| items.peek().map(|next| next.as_str()))
        } else {
            None
        };
        if drop(&name, value) {
            if takes_value && attached.is_none() {
                items.next();
            }
        } else {
            kept.push(item.clone());
        }
    }
    kept
}
