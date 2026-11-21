//! `thinking` in the model list whatever the chat template says (C-5.1,
//! C-5.2, S-6.21), a `thinking` setting outside the three values, and
//! thinking switched off the way each switchable template expects (S-6.14,
//! S-6.15, C-4.1), checked from outside with the fake llama-server.

use std::fs;
use std::time::Duration;

use gateway_conformance::GatewayCommand;
use gateway_conformance::discovery::{discovery_path, log_path};
use gateway_fakes::llama::{self, Control, Reply, Start};
use harness_gateway_client::fetch_model_catalog;
use serde_json::{Value, json};

use super::chat::{blocks, chats, open};
use super::harness_client::{api_root, block_on};
use super::tests::{finish, launch, runs, setup, wait_for_list};

/// For a Gateway expected to stop by itself.
const EXIT_TIMEOUT: Duration = Duration::from_secs(30);

/// A template that holds `enable_thinking` and `reasoning_effort` and
/// quotes levels: "on/off and effort" (S-6.14).
const ON_OFF_AND_EFFORT: &str = "{%- if enable_thinking is defined and enable_thinking is false %}{{- '<think>\\n\\n</think>' }}{%- endif %}{%- if reasoning_effort == 'low' %}short{%- elif reasoning_effort == 'high' %}long{%- endif %}{%- for message in messages %}{{- message.content }}{%- endfor %}";

/// A template that holds only `reasoning_effort`, whose own check lists
/// `low`, `medium` and `high`: "effort only" (S-6.14).
const EFFORT_ONLY: &str = "{% if reasoning_effort not in ['low', 'medium', 'high'] %}{{ raise_exception('bad effort') }}{% endif %}{%- for message in messages %}{{- message.content }}{%- endfor %}";

/// "Effort only" whose check also allows `none`.
const EFFORT_ONLY_WITH_NONE: &str = "{% if reasoning_effort not in ['none', 'low', 'high'] %}{{ raise_exception('bad effort') }}{% endif %}{%- for message in messages %}{{- message.content }}{%- endfor %}";

/// A template with think tags: "always thinks" (S-6.14).
const THINK_TAGS: &str = "{%- for message in messages %}{{- '<think>\\n' }}{{- message.content }}{{- '\\n</think>' }}{%- endfor %}";

/// A template that writes earlier thinking back: "always thinks".
const REASONING_CONTENT: &str = "{%- for message in messages %}{{- message.reasoning_content }}{{- message.content }}{%- endfor %}";

/// A template with words that look like thinking settings but are none of
/// S-6.14's: "cannot think".
const ODD: &str = "{%- if thinking_mode == 'maybe' or think_budget %}{{- 'hmm' }}{%- endif %}{%- for message in messages %}{{- message.content }}{%- endfor %}";

/// A fake start that reports `template`.
fn reporting(template: &str) -> Start {
    Start {
        chat_template: template.to_owned(),
        ..Start::default()
    }
}

#[test]
fn c5_1_c5_2_s6_21_every_entry_says_never_always_or_switchable_whatever_the_template() {
    // Old bug https://github.com/cppalliance/runvil-workshop/issues/11
    // (ISSUES-SURVEY.md): one model with a
    // thinking value other than the three made Workshop drop the whole
    // model list.
    let cases: [(&str, &str, &str, &str); 11] = [
        ("on-off-and-effort", ON_OFF_AND_EFFORT, "", "switchable"),
        ("on-off", llama::THINKING_TEMPLATE, "", "switchable"),
        ("effort-only", EFFORT_ONLY, "", "switchable"),
        ("think-tags", THINK_TAGS, "", "always"),
        ("reasoning-content", REASONING_CONTENT, "", "always"),
        ("plain", llama::PLAIN_TEMPLATE, "", "never"),
        ("odd", ODD, "", "never"),
        ("no-template", "", "", "never"),
        (
            "told-never",
            llama::THINKING_TEMPLATE,
            "thinking = \"never\"\n",
            "never",
        ),
        (
            "told-always",
            llama::PLAIN_TEMPLATE,
            "thinking = \"always\"\n",
            "always",
        ),
        (
            "told-switchable",
            llama::PLAIN_TEMPLATE,
            "thinking = \"switchable\"\n",
            "switchable",
        ),
    ];
    let control = Control {
        starts: cases
            .iter()
            .map(|(_, template, _, _)| reporting(template))
            .collect(),
        ..Control::default()
    };
    let models: Vec<(&str, &str)> = cases
        .iter()
        .map(|(name, _, lines, _)| (*name, *lines))
        .collect();
    let names: Vec<&str> = cases.iter().map(|(name, ..)| *name).collect();
    let setup = setup("every_entry_says_a_known_thinking", &control, &models, "");
    let (gateway, found) = launch(&setup);
    let list = wait_for_list(&found, &names);
    for (entry, (name, _, _, expected)) in list["data"].as_array().unwrap().iter().zip(&cases) {
        assert_eq!(entry["id"], *name);
        let thinking = entry["thinking"].as_str().unwrap_or_default();
        assert!(
            ["never", "always", "switchable"].contains(&thinking),
            "{name}: {entry}"
        );
        assert_eq!(thinking, *expected, "{name}: {entry}");
    }
    // The Harness client takes the whole list, every model in it (C-5.2).
    let catalog = block_on(fetch_model_catalog(&api_root(&found), &found.api_key)).unwrap();
    let seen: Vec<&str> = catalog
        .models()
        .iter()
        .map(|model| model.id().name())
        .collect();
    assert_eq!(seen, names);
    finish(setup, gateway);
}

#[test]
fn s6_21_c5_1_a_thinking_setting_other_than_the_three_stops_start_up_naming_it() {
    // Old bug https://github.com/cppalliance/runvil-workshop/issues/11
    // (ISSUES-SURVEY.md): an unfamiliar thinking
    // value must never reach the model list.
    for (index, value) in ["maybe", "Always", "on", ""].iter().enumerate() {
        let setup = setup(
            &format!("a_thinking_setting_other_than_the_three_{index}"),
            &Control::default(),
            &[("m", &format!("thinking = \"{value}\"\n"))],
            "",
        );
        let home = &setup.home;
        let finished = GatewayCommand::new(home)
            .env("RUNVIL_LLAMA_SERVER", &setup.program)
            .run(EXIT_TIMEOUT)
            .unwrap();
        assert!(!finished.status.success(), "{value:?}: it started");
        let log = fs::read_to_string(log_path(home)).unwrap_or_default();
        assert!(
            log.contains("local_model \"m\".thinking: one of never, always, switchable"),
            "{value:?}: {log}"
        );
        assert!(!discovery_path(home).exists(), "{value:?}");
        assert!(runs(&setup).is_empty(), "{value:?}");
        setup.home.remove().unwrap();
    }
}

#[test]
fn s6_15_s6_14_c4_1_thinking_is_switched_off_the_way_each_switchable_template_expects() {
    // Old bug https://github.com/cppalliance/runvil/issues/70
    // (ISSUES-SURVEY.md): thinking could not be switched
    // off on models that allow it. The Harness client switches it off with
    // `chat_template_kwargs.enable_thinking: false` (C-4.1).
    let reply = Reply {
        content: "Done.".to_owned(),
        reasoning: Some("Let me think.".to_owned()),
        ..Reply::default()
    };
    let cases = [
        (
            "on-off-and-effort",
            ON_OFF_AND_EFFORT,
            json!({"enable_thinking": false}),
        ),
        (
            "on-off",
            llama::THINKING_TEMPLATE,
            json!({"enable_thinking": false}),
        ),
        (
            "effort-only",
            EFFORT_ONLY,
            json!({"reasoning_effort": "low"}),
        ),
        (
            "effort-only-with-none",
            EFFORT_ONLY_WITH_NONE,
            json!({"reasoning_effort": "none"}),
        ),
    ];
    let control = Control {
        starts: cases
            .iter()
            .map(|(_, template, _)| Start {
                reply: reply.clone(),
                ..reporting(template)
            })
            .collect(),
        ..Control::default()
    };
    let models: Vec<(&str, &str)> = cases.iter().map(|(name, ..)| (*name, "")).collect();
    let names: Vec<&str> = cases.iter().map(|(name, ..)| *name).collect();
    let setup = setup("thinking_switched_off_per_template", &control, &models, "");
    let (gateway, found) = launch(&setup);
    let list = wait_for_list(&found, &names);
    for entry in list["data"].as_array().unwrap() {
        assert_eq!(entry["thinking"], "switchable", "{entry}");
    }
    for (index, (name, _, expected)) in cases.iter().enumerate() {
        let body = json!({
            "model": name,
            "messages": [{"role": "user", "content": "Say hello."}],
            "stream": true,
            "chat_template_kwargs": {"enable_thinking": false},
        });
        let all = blocks(&mut open(&found, &body.to_string()));
        assert_eq!(
            all.last().map(String::as_str),
            Some("data: [DONE]"),
            "{name}"
        );
        let received: Value = chats(&setup)[index].json().unwrap();
        assert_eq!(received["model"], *name);
        assert_eq!(received["chat_template_kwargs"], *expected, "{name}");
        assert!(
            received.get("reasoning_effort").is_none(),
            "{name}: {received}"
        );
    }
    finish(setup, gateway);
}
