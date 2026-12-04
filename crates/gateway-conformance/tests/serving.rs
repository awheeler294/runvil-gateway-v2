//! The serving routes beyond chat (feature 14), checked from outside: the
//! built Gateway, the fake llama-server named by `RUNVIL_LLAMA_SERVER`
//! (installed in the test folder with its state folder), and the routes
//! and the requests the fake records (the conductor's ruling 9 of feature
//! 14; `tests/models.rs` is full).
//!
//! One module per part: `setup.rs` (the Gateway and fake each test
//! starts), `info.rs` (the model server's own routes, S-4.10 to S-4.12),
//! `count.rs` (counting a chat's tokens, S-4.5), `router.rs`
//! (llama-server's router routes and `/health`'s models, S-4.13, S-4.15),
//! `completions.rs` (old-style completions, S-4.4) and `responses.rs`
//! (OpenAI Responses, S-4.9, S-5.5), `messages.rs` (Anthropic Messages
//! and their count, S-4.6 to S-4.8), `embeddings.rs` (embeddings, C-15.1,
//! S-15.31), `helper.rs` (the default embedding helper, S-15.32, S-15.36,
//! S-15.37, S-15.40 to S-15.42, S-10.13), `rerank.rs` (rerank, C-15.2,
//! S-15.43, S-15.44) and `chat_body.rs` (the body a local chat sends, S-5.13 to S-5.22) and `errors.rs` (every serving
//! route's errors and what reaches the model server, S-4.2, S-4.18,
//! S-4.19).

#[cfg(test)]
#[path = "serving/setup.rs"]
mod setup;

#[cfg(test)]
#[path = "serving/info.rs"]
mod info;

#[cfg(test)]
#[path = "serving/count.rs"]
mod count;

#[cfg(test)]
#[path = "serving/router.rs"]
mod router;

#[cfg(test)]
#[path = "serving/completions.rs"]
mod completions;

#[cfg(test)]
#[path = "serving/responses.rs"]
mod responses;

#[cfg(test)]
#[path = "serving/messages.rs"]
mod messages;

#[cfg(test)]
#[path = "serving/errors.rs"]
mod errors;

#[cfg(test)]
#[path = "serving/embeddings.rs"]
mod embeddings;

#[cfg(test)]
#[path = "serving/helper.rs"]
mod helper;

#[cfg(test)]
#[path = "serving/rerank.rs"]
mod rerank;

#[cfg(test)]
#[path = "serving/choose.rs"]
mod choose;

#[cfg(test)]
#[path = "serving/chat_checks.rs"]
mod chat_checks;

#[cfg(test)]
#[path = "serving/chat_body.rs"]
mod chat_body;

#[cfg(test)]
#[path = "serving/chat_words.rs"]
mod chat_words;

#[cfg(test)]
#[path = "serving/chat_several.rs"]
mod chat_several;

#[cfg(test)]
#[path = "serving/chat_clean.rs"]
mod chat_clean;
