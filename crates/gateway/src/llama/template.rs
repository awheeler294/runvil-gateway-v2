//! What a model's chat template understands about thinking (S-6.14), and
//! the `thinking` a local model shows in the model list (S-6.21), `never`
//! for embedding and classifier models.

use schemars::JsonSchema;
use serde::Serialize;

use super::models::ModelKind;

/// The thinking levels a template may quote, weakest first (S-6.14).
pub(crate) const LEVELS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

/// What a chat template understands (S-6.14).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    /// On/off and effort.
    OnOffAndEffort,
    /// On/off only.
    OnOffOnly,
    /// Effort only.
    EffortOnly,
    /// Always thinks.
    AlwaysThinks,
    /// Cannot think.
    CannotThink,
}

/// Everything S-6.14 reads from a reported chat template.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Template {
    /// Its kind.
    pub(crate) kind: Kind,
    /// Its levels: for "on/off and effort" the quoted ones of [`LEVELS`],
    /// for "effort only" those its own check lists (else the quoted ones
    /// when both `low` and `high` are quoted); otherwise none.
    pub(crate) levels: Vec<String>,
    /// Whether it keeps earlier thinking (it holds `preserve_thinking`).
    pub(crate) keeps_thinking: bool,
    /// Whether it can use tools ([`takes_tools`], S-5.12).
    pub(crate) takes_tools: bool,
    /// The template itself, kept for S-5.23 (the model's control words).
    pub(crate) text: String,
}

impl Template {
    /// Reads `template` by S-6.14's plain text checks.
    pub(crate) fn read(template: &str) -> Self {
        let kind = kind(template);
        let levels = match kind {
            Kind::OnOffAndEffort => quoted_levels(template),
            Kind::EffortOnly => checked_levels(template).unwrap_or_else(|| {
                if quotes(template, "low") && quotes(template, "high") {
                    quoted_levels(template)
                } else {
                    Vec::new()
                }
            }),
            Kind::OnOffOnly | Kind::AlwaysThinks | Kind::CannotThink => Vec::new(),
        };
        Self {
            kind,
            levels,
            keeps_thinking: template.contains("preserve_thinking"),
            takes_tools: takes_tools(template),
            text: template.to_owned(),
        }
    }
}

/// Whether `template` quotes `word` in single or double quotes.
fn quotes(template: &str, word: &str) -> bool {
    template.contains(&format!("'{word}'")) || template.contains(&format!("\"{word}\""))
}

/// The levels of [`LEVELS`] that `template` quotes, weakest first.
fn quoted_levels(template: &str) -> Vec<String> {
    LEVELS
        .iter()
        .filter(|level| quotes(template, level))
        .map(|level| (*level).to_owned())
        .collect()
}

/// The levels an effort-only template's own check lists: the quoted words
/// of the list in `{% if reasoning_effort not in [...] %}` when the `if`
/// leads to `raise_exception(` (before its `endif`).
fn checked_levels(template: &str) -> Option<Vec<String>> {
    const CHECK: &str = "reasoning_effort not in [";
    let start = template.find(CHECK)? + CHECK.len();
    let rest = template.get(start..)?;
    let end = rest.find(']')?;
    let body = rest.get(end..)?;
    let body = body.get(..body.find("endif").unwrap_or(body.len()))?;
    if !body.contains("raise_exception(") {
        return None;
    }
    let list = rest.get(..end)?;
    let levels: Vec<String> = list
        .split(',')
        .map(|item| item.trim().trim_matches(['\'', '"']).to_owned())
        .filter(|item| !item.is_empty())
        .collect();
    (!levels.is_empty()).then_some(levels)
}

/// Whether `template` can use tools (S-5.12): it contains `tool`, and at
/// least one piece of its template code (`{% ... %}` or `{{ ... }}`;
/// comments and the text around them do not count) mentions `tools`,
/// `tool_calls`, or a quoted `'tool'` or `"tool"`.
pub(crate) fn takes_tools(template: &str) -> bool {
    if !template.contains("tool") {
        return false;
    }
    let mentions = |code: &str| {
        code.contains("tools")
            || code.contains("tool_calls")
            || code.contains("'tool'")
            || code.contains("\"tool\"")
    };
    let mut rest = template;
    while let Some(at) = rest.find('{') {
        let after = &rest[at + 1..];
        let close = match after.chars().next() {
            Some('%') => "%}",
            Some('{') => "}}",
            Some('#') => "#}",
            _ => {
                rest = after;
                continue;
            }
        };
        let body = &after[1..];
        let end = body.find(close).unwrap_or(body.len());
        if close != "#}" && mentions(&body[..end]) {
            return true;
        }
        rest = &body[(end + close.len()).min(body.len())..];
    }
    false
}

/// The kind of `template`, by S-6.14's plain text checks.
pub(crate) fn kind(template: &str) -> Kind {
    let has = |text: &str| template.contains(text);
    let quotes_a_level = LEVELS.iter().any(|level| quotes(template, level));
    if has("reasoning_effort") && has("enable_thinking") && quotes_a_level {
        Kind::OnOffAndEffort
    } else if has("enable_thinking") {
        Kind::OnOffOnly
    } else if has("reasoning_effort") {
        Kind::EffortOnly
    } else if (has("<think>") && has("</think>")) || has("reasoning_content") {
        Kind::AlwaysThinks
    } else {
        Kind::CannotThink
    }
}

/// `thinking` in the model list (S-6.21, C-5.1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Thinking {
    /// It never thinks.
    Never,
    /// It always thinks.
    Always,
    /// A request can switch it on and off.
    Switchable,
}

impl Thinking {
    /// `never` for a model of a `model_kind` that never thinks (S-6.21:
    /// embedding and classifier models), whatever its key or template; else
    /// the model's `thinking` key when set (already checked, S-6.21);
    /// otherwise from the chat template the model server reported at load,
    /// `never` when it reported none.
    pub(crate) fn of(model_kind: ModelKind, setting: Option<&str>, template: Option<&str>) -> Self {
        Self::of_kind(model_kind, setting, template.map(kind))
    }

    /// [`Self::of`] with the template's kind as read at load.
    pub(crate) fn of_kind(
        model_kind: ModelKind,
        setting: Option<&str>,
        template: Option<Kind>,
    ) -> Self {
        if model_kind.never_thinks() {
            return Self::Never;
        }
        match setting {
            Some("never") => return Self::Never,
            Some("always") => return Self::Always,
            Some("switchable") => return Self::Switchable,
            _ => {}
        }
        match template {
            Some(Kind::OnOffAndEffort | Kind::OnOffOnly | Kind::EffortOnly) => Self::Switchable,
            Some(Kind::AlwaysThinks) => Self::Always,
            Some(Kind::CannotThink) | None => Self::Never,
        }
    }
}

#[cfg(test)]
#[path = "template-tests.rs"]
mod tests;
