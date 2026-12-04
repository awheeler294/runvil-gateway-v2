//! A model's own control words (S-5.23): text in a conversation that copies
//! them could start a new turn in the prompt, so each running model gets
//! two lists, "full" and "turn boundary", built once on its first chat from
//! its vocabulary, its chat template and its special tokens. A model with
//! no words gets the fallback lists (S-5.26). [`Cell`] holds a model's
//! lists beside its template; chats disarm with them (S-5.24, S-5.25).

use std::collections::HashSet;
use std::sync::{Arc, OnceLock};

use crate::library::gguf::Source;

mod fallback;
mod matcher;
mod template;

pub(crate) use matcher::Matcher;

/// Mistral's labels, which are never control words (S-5.23).
const LABELS: [&str; 3] = ["[ARGS]", "[CALL_ID]", "[TOOL_CONTENT]"];

/// The roles a template that builds `<|` + role + `|>` adds (S-5.23).
const ROLES: [&str; 8] = [
    "system",
    "user",
    "assistant",
    "tool",
    "ipython",
    "function",
    "developer",
    "human",
];

/// The most words kept for one model.
const WORD_LIMIT: usize = 30_000;

/// A model's two lists (S-5.23).
#[derive(Debug)]
pub(crate) struct Words {
    /// Every word.
    pub(crate) full: Matcher,
    /// The words that match the fallback turn-boundary list, plus any the
    /// fallback list does not know.
    pub(crate) turn: Matcher,
}

impl Words {
    /// The fallback lists (S-5.26).
    pub(crate) fn fallback() -> Self {
        Self {
            full: fallback::full(),
            turn: fallback::turn_boundary(),
        }
    }

    /// The lists of a model with `source` read from its file (`None` when
    /// it could not be read) and the chat template `template` its server
    /// reports (else the file's own).
    pub(crate) fn of(source: Option<&Source>, template: Option<&str>) -> Self {
        let known = fallback::full();
        let vocabulary: HashSet<&str> = source.map_or_else(HashSet::new, |source| {
            source.tokens.iter().map(String::as_str).collect()
        });
        let mut words: Vec<String> = Vec::new();
        let mut seen: HashSet<String> = HashSet::new();
        let mut keep = |word: &str| {
            if words.len() < WORD_LIMIT && !LABELS.contains(&word) && seen.insert(word.to_owned()) {
                words.push(word.to_owned());
            }
        };
        for token in &vocabulary {
            if known.finds(token) {
                keep(token);
            }
        }
        let template = template.or_else(|| source.and_then(|source| source.template.as_deref()));
        if let Some(text) = template {
            let found = template::read(text);
            for word in &found.delimiters {
                if vocabulary.contains(word.as_str()) || known.finds(word) {
                    keep(word);
                }
            }
            for (name, token) in source.map_or(&[][..], |source| &source.specials[..]) {
                if found.variables.contains(name) {
                    keep(token);
                }
            }
            if found.builds_roles {
                for role in ROLES {
                    keep(&format!("<|{role}|>"));
                }
            }
            for prefix in &found.builds_names {
                keep(&format!("{prefix}example>"));
            }
        }
        if words.is_empty() {
            return Self::fallback();
        }
        let boundary = fallback::turn_boundary();
        let turn: Vec<&str> = words
            .iter()
            .map(String::as_str)
            .filter(|word| boundary.finds(word) || !known.finds(word))
            .collect();
        Self {
            full: Matcher::of(&words.iter().map(String::as_str).collect::<Vec<_>>(), false),
            turn: Matcher::of(&turn, false),
        }
    }
}

/// A model's lists, built on its first chat and kept with its running
/// server (cloned handles share them).
#[derive(Debug, Clone, Default)]
pub(crate) struct Cell(Arc<OnceLock<Arc<Words>>>);

/// A cache is not part of what an upstream is: two are always equal.
impl PartialEq for Cell {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl Eq for Cell {}

impl Cell {
    /// The lists, when built.
    pub(crate) fn get(&self) -> Option<Arc<Words>> {
        self.0.get().cloned()
    }

    /// The lists, built by `build` when this is the first time.
    pub(crate) fn get_or_build(&self, build: impl FnOnce() -> Words) -> Arc<Words> {
        Arc::clone(self.0.get_or_init(|| Arc::new(build())))
    }
}

#[cfg(test)]
#[path = "words-tests.rs"]
mod tests;
