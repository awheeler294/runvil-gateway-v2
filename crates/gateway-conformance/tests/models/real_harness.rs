//! Runvil's real chat client, `harness-gateway-client` at the pinned
//! commit, against the built Gateway with the real model behind it
//! (C-17.1, layer 2, with a real model; C-4.1, C-4.2, C-5.1): the model
//! list read as the client's catalog, and streamed rounds with thinking
//! off and on. The model's wording is free: only the shape is checked.

use harness_gateway_client::{StreamDelta, fetch_model_catalog};
use runvil::model::{CompletionOptions, CompletionResult, Message, ThinkingMode};

use super::super::harness_client::{api_root, block_on, client, round};
use super::{CONTEXT, NAME, finish, start};

/// The text of the pieces that `keep` picks.
fn joined(pieces: &[StreamDelta], keep: fn(&StreamDelta) -> Option<&str>) -> String {
    pieces.iter().filter_map(keep).collect()
}

fn text(piece: &StreamDelta) -> Option<&str> {
    match piece {
        StreamDelta::Text(text) => Some(text),
        _ => None,
    }
}

fn reasoning(piece: &StreamDelta) -> Option<&str> {
    match piece {
        StreamDelta::Reasoning(text) => Some(text),
        _ => None,
    }
}

#[test]
fn c17_1_c4_1_c4_2_c5_1_the_real_harness_client_completes_streamed_rounds_with_the_real_model() {
    let Some(model) = start("real_harness_round", CONTEXT, "") else {
        return;
    };
    let found = &model.found;
    // The model list, as the client reads it.
    let catalog = block_on(fetch_model_catalog(&api_root(found), &found.api_key)).unwrap();
    let seen: Vec<(&str, u32, ThinkingMode)> = catalog
        .models()
        .iter()
        .map(|entry| (entry.id().name(), entry.context().get(), entry.thinking()))
        .collect();
    assert_eq!(seen, [(NAME, CONTEXT, ThinkingMode::Switchable)]);
    let client = client(found);
    // Thinking off: text only, every piece handed over as it came.
    let options = CompletionOptions::new(NAME).with_thinking(false);
    let (completion, pieces) = round(
        &client,
        &[Message::user("Say hello in a few words.")],
        &options,
    );
    let completion = completion.unwrap();
    let CompletionResult::Text(reply) = completion.result() else {
        panic!("not text: {:?}", completion.result());
    };
    assert!(!reply.trim().is_empty(), "{completion:?}");
    assert_eq!(joined(&pieces, text), *reply);
    assert_eq!(joined(&pieces, reasoning), "");
    assert_eq!(completion.reasoning_content(), None);
    assert_eq!(completion.finish_reason(), Some("stop"));
    assert_eq!(completion.model(), NAME);
    eprintln!("off: {reply:?} in {} pieces", pieces.len());
    // Thinking on: reasoning kept apart from the answer.
    let options = CompletionOptions::new(NAME).with_thinking(true);
    let (completion, pieces) = round(
        &client,
        &[Message::user("What is 2 + 3? Answer with the number only.")],
        &options,
    );
    let completion = completion.unwrap();
    let CompletionResult::Text(reply) = completion.result() else {
        panic!("not text: {:?}", completion.result());
    };
    let thought = completion.reasoning_content().unwrap_or_default();
    assert!(!thought.trim().is_empty(), "{completion:?}");
    assert_eq!(joined(&pieces, reasoning), thought);
    assert!(reply.contains('5'), "{completion:?}");
    assert!(!reply.contains("<think>"), "{completion:?}");
    eprintln!(
        "on: {} characters of reasoning, then {reply:?}",
        thought.len()
    );
    finish(model);
}
