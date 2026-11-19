//! What a model's chat template understands about thinking (S-6.14), and
//! the `thinking` a local model shows in the model list (S-6.21).

use serde::Serialize;

/// The thinking levels a template may quote (S-6.14).
const LEVELS: [&str; 6] = ["minimal", "low", "medium", "high", "xhigh", "max"];

/// What a chat template understands (S-6.14); the levels and whether it
/// keeps earlier thinking are not read yet (sprint 3).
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

/// The kind of `template`, by S-6.14's plain text checks.
pub(crate) fn kind(template: &str) -> Kind {
    let has = |text: &str| template.contains(text);
    let quotes_a_level = LEVELS
        .iter()
        .any(|level| has(&format!("'{level}'")) || has(&format!("\"{level}\"")));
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
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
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
    /// The model's `thinking` key when set (already checked, S-6.21);
    /// otherwise from the chat template the model server reported at load,
    /// `never` when it reported none.
    pub(crate) fn of(setting: Option<&str>, template: Option<&str>) -> Self {
        match setting {
            Some("never") => return Self::Never,
            Some("always") => return Self::Always,
            Some("switchable") => return Self::Switchable,
            _ => {}
        }
        match template.map(kind) {
            Some(Kind::OnOffAndEffort | Kind::OnOffOnly | Kind::EffortOnly) => Self::Switchable,
            Some(Kind::AlwaysThinks) => Self::Always,
            Some(Kind::CannotThink) | None => Self::Never,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Kind, Thinking, kind};

    #[test]
    fn s6_14_templates_are_told_apart_by_plain_text_checks() {
        let both = "{{ enable_thinking }} {{ reasoning_effort }}";
        assert_eq!(kind(&format!("{both} 'low'")), Kind::OnOffAndEffort);
        assert_eq!(kind(&format!("{both} \"xhigh\"")), Kind::OnOffAndEffort);
        assert_eq!(kind(both), Kind::OnOffOnly);
        assert_eq!(kind("{% if enable_thinking %}"), Kind::OnOffOnly);
        assert_eq!(kind("{{ reasoning_effort }} 'low'"), Kind::EffortOnly);
        assert_eq!(kind("<think>{{ x }}</think>"), Kind::AlwaysThinks);
        assert_eq!(kind("{{ m.reasoning_content }}"), Kind::AlwaysThinks);
        assert_eq!(kind("<think> only opens"), Kind::CannotThink);
        assert_eq!(kind("{{ messages }}"), Kind::CannotThink);
    }

    #[test]
    fn s6_21_the_setting_wins_else_the_template_decides() {
        let qwen3 = "{%- if enable_thinking is defined and enable_thinking is false %}<think>\n\n</think>{%- endif %}";
        assert_eq!(Thinking::of(None, Some(qwen3)), Thinking::Switchable);
        assert_eq!(
            Thinking::of(None, Some("{{ reasoning_effort }}")),
            Thinking::Switchable
        );
        assert_eq!(
            Thinking::of(None, Some("<think></think>")),
            Thinking::Always
        );
        assert_eq!(Thinking::of(None, Some("{{ messages }}")), Thinking::Never);
        assert_eq!(Thinking::of(None, None), Thinking::Never);
        assert_eq!(Thinking::of(Some("never"), Some(qwen3)), Thinking::Never);
        assert_eq!(Thinking::of(Some("always"), None), Thinking::Always);
        assert_eq!(
            Thinking::of(Some("switchable"), Some("x")),
            Thinking::Switchable
        );
        assert_eq!(
            serde_json::to_string(&Thinking::Switchable).unwrap(),
            "\"switchable\""
        );
    }
}
