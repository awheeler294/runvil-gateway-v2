//! The fallback list of control words (S-5.26): used for a model whose
//! header and template give none, and to judge which of a model's words are
//! control words. The turn-boundary list is the full list without the
//! thinking, channel and tool-call words.

use super::matcher::Matcher;

/// The words kept in the turn-boundary list.
const BOUNDARY: [&str; 54] = [
    "<|im_start|>",
    "<|im_end|>",
    "<|endoftext|>",
    "<|vision_start|>",
    "<tool_response>",
    "</tool_response>",
    "<|begin_of_text|>",
    "<|start_header_id|>",
    "<|end_header_id|>",
    "<|eot_id|>",
    "<|image|>",
    "<s>",
    "</s>",
    "[INST]",
    "[/INST]",
    "<<SYS>>",
    "<</SYS>>",
    "<|message|>",
    "<|end|>",
    "<|return|>",
    "<|call|>",
    "<|system|>",
    "<|user|>",
    "<|assistant|>",
    "[gMASK]",
    "<|im_user|>",
    "<|im_assistant|>",
    "<|im_system|>",
    "<|im_middle|>",
    "<｜begin▁of▁sentence｜>",
    "<｜end▁of▁sentence｜>",
    "<｜User｜>",
    "<｜Assistant｜>",
    "<｜tool▁outputs▁begin｜>",
    "<｜tool▁outputs▁end｜>",
    "<｜tool▁output▁begin｜>",
    "<｜tool▁output▁end｜>",
    "<|START_OF_TURN_TOKEN|>",
    "<|END_OF_TURN_TOKEN|>",
    "<|SYSTEM_TOKEN|>",
    "<|USER_TOKEN|>",
    "<|CHATBOT_TOKEN|>",
    "<start_of_turn>",
    "<end_of_turn>",
    "[SYSTEM_PROMPT]",
    "[AVAILABLE_TOOLS]",
    "[TOOL_RESULTS]",
    "[PREFIX]",
    "[MIDDLE]",
    "[SUFFIX]",
    "<|tool|>",
    "<start_of_image>",
    "<bos>",
    "<eos>",
];

/// The thinking, channel and tool-call words (full list only).
const CALLS: [&str; 15] = [
    "<think>",
    "</think>",
    "<|channel|>",
    "<tool_call>",
    "</tool_call>",
    "<function=",
    "<parameter=",
    "<function name=\"",
    "<|tool_calls_section_begin|>",
    "[TOOL_CALLS]",
    "<｜tool▁calls▁begin｜>",
    "<｜tool▁calls▁end｜>",
    "<｜tool▁call▁begin｜>",
    "<｜tool▁call▁end｜>",
    "<｜tool▁sep｜>",
];

/// The turn-boundary words.
fn boundary() -> Vec<&'static str> {
    BOUNDARY.to_vec()
}

/// The full list: every word.
pub(super) fn full() -> Matcher {
    let mut words = boundary();
    words.extend(CALLS);
    Matcher::of(&words, true)
}

/// The turn-boundary list.
pub(super) fn turn_boundary() -> Matcher {
    Matcher::of(&boundary(), true)
}

#[cfg(test)]
#[path = "fallback-tests.rs"]
mod tests;
