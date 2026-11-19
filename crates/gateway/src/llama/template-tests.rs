use super::{Kind, Template, Thinking, kind};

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

fn levels(template: &str) -> Vec<String> {
    Template::read(template).levels
}

#[test]
fn s6_14_on_off_and_effort_levels_are_the_quoted_ones() {
    let template = "{{ enable_thinking }}{% if reasoning_effort == \"max\" %}{% elif reasoning_effort == 'low' %}{% endif %}";
    let read = Template::read(template);
    assert_eq!(read.kind, Kind::OnOffAndEffort);
    assert_eq!(read.levels, ["low", "max"]);
    assert!(!read.keeps_thinking);
}

#[test]
fn s6_14_effort_only_levels_come_from_its_own_check_first() {
    let checked = "{% if reasoning_effort not in ['none', 'low', 'high'] %}{{ raise_exception('bad effort') }}{% endif %} 'medium'";
    assert_eq!(levels(checked), ["none", "low", "high"]);
    // A list that does not lead to an exception is not a check.
    let unchecked = "{% if reasoning_effort not in ['low'] %}x{% endif %}{{ raise_exception('later') }} 'low' 'high' 'medium'";
    assert_eq!(levels(unchecked), ["low", "medium", "high"]);
    // Without a check: the quoted levels when both low and high are quoted.
    assert_eq!(
        levels("{{ reasoning_effort }} \"low\" 'medium' 'high'"),
        ["low", "medium", "high"]
    );
    assert!(levels("{{ reasoning_effort }} 'low' 'medium'").is_empty());
    // Other kinds have none.
    assert!(levels("{{ enable_thinking }} 'low' 'high'").is_empty());
}

#[test]
fn s6_14_preserve_thinking_means_it_keeps_earlier_thinking() {
    let read = Template::read("{{ enable_thinking }}{% if preserve_thinking %}{% endif %}");
    assert_eq!(read.kind, Kind::OnOffOnly);
    assert!(read.keeps_thinking);
    assert!(!Template::read("{{ messages }}").keeps_thinking);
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
