//! The help's option blocks as S-11.14 reads them, for
//! `GET /admin/llama/options`: each option name with its description.
//!
//! A block starts at a line beginning with `-`; its names are those of
//! the option column ([`super::option_head`]). Its description is the
//! rest of that line after the names and any value placeholder (one word,
//! up to the next space), joined with the block's following indented lines
//! by single spaces, up to a blank line, a line that is not indented or the
//! next block. A line such as `----- common params -----` names nothing and
//! so ends the block before it. Blocks whose description says "argument has
//! been removed" (in any letter case) are left out.

use std::collections::BTreeMap;

use super::option_head;

/// What marks a block as an option that no longer works (S-11.14).
const REMOVED: &str = "argument has been removed";

/// One block being read: its names and the pieces of its description.
struct Block<'a> {
    names: Vec<&'a str>,
    pieces: Vec<&'a str>,
}

/// Each option name the blocks of the help text `text` give, with its
/// description (S-11.14).
pub(super) fn described(text: &str) -> BTreeMap<String, String> {
    let mut flags = BTreeMap::new();
    let mut block: Option<Block<'_>> = None;
    for line in text.lines() {
        let line = line.trim_end();
        if line.starts_with('-') {
            finish(block.take(), &mut flags);
            let (names, takes_value, rest) = option_head(line);
            let first = if takes_value {
                rest.split_once(' ').map_or("", |(_, after)| after)
            } else {
                rest
            };
            block = Some(Block {
                names,
                pieces: vec![first.trim()],
            });
        } else if line.is_empty() || !line.starts_with(char::is_whitespace) {
            finish(block.take(), &mut flags);
        } else if let Some(block) = block.as_mut() {
            block.pieces.push(line.trim());
        }
    }
    finish(block, &mut flags);
    flags
}

/// Adds the names of `block` with its description to `flags`, unless it
/// names nothing or its option has been removed.
fn finish(block: Option<Block<'_>>, flags: &mut BTreeMap<String, String>) {
    let Some(block) = block else {
        return;
    };
    let description = block
        .pieces
        .iter()
        .filter(|piece| !piece.is_empty())
        .copied()
        .collect::<Vec<_>>()
        .join(" ");
    if description.to_ascii_lowercase().contains(REMOVED) {
        return;
    }
    for name in block.names {
        flags.insert(name.to_owned(), description.clone());
    }
}

#[cfg(test)]
#[path = "flags-tests.rs"]
mod tests;
