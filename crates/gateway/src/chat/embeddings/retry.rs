//! Inputs too long are shortened and sent again (S-15.34). With `truncate`
//! true (the default), a 400 or 500 from the model server whose message
//! says an input is too large (llama-server's own three messages, each
//! giving a limit) makes the Gateway cut the inputs and send them again,
//! at most twice, each retry with the smallest limit seen. When nothing
//! could be cut, or a tokenize call failed, the refusal is answered as it
//! came, as it is with `truncate` false (S-4.18); the model server's
//! refusals reach this code as errors, their message the model server's.

use axum::http::StatusCode;
use axum::response::Response;
use serde_json::{Map, Value, json};

use super::PATH;
use crate::chat::count::{STEP_LIMIT, step};
use crate::chat::llama_routes::TOKENIZE;
use crate::chat::{Ask, ready, relayed};
use crate::http::Gate;
use crate::http::error::ApiError;

/// How many times the inputs are sent again.
const RETRIES: usize = 2;

/// `request`'s answer from the model `name`, shortened and sent again
/// while the model server refuses an input as too large (S-15.34). The
/// model server's refusals are errors here, as S-4.18 makes them.
pub(super) async fn send(
    gate: &Gate,
    name: &str,
    request: &mut Map<String, Value>,
    truncate: bool,
) -> Result<Response, ApiError> {
    let mut outcome = relayed(gate, name, Ask::Post(PATH, request, None)).await;
    if !truncate {
        return outcome;
    }
    let original = request.get("input").cloned().unwrap_or(Value::Null);
    let mut shortening = Shortening::new(&original);
    let mut limit: Option<usize> = None;
    for _ in 0..RETRIES {
        let Err(refusal) = &outcome else {
            break;
        };
        if refusal.status() != StatusCode::BAD_REQUEST
            && refusal.status() != StatusCode::INTERNAL_SERVER_ERROR
        {
            break;
        }
        let Some(seen) = limit_of(refusal.message()) else {
            break;
        };
        let smallest = limit.map_or(seen, |limit| limit.min(seen));
        limit = Some(smallest);
        let Some(input) = shortening.cut(gate, name, smallest).await else {
            break;
        };
        request.insert("input".to_owned(), input);
        outcome = relayed(gate, name, Ask::Post(PATH, request, None)).await;
    }
    outcome
}

/// The limit a refusal's message gives, in tokens (S-15.34): the batch
/// size, the context size, or the available context size less one.
fn limit_of(text: &str) -> Option<usize> {
    let after = |marker: &str| {
        let rest = &text[text.find(marker)? + marker.len()..];
        let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
        digits.parse::<usize>().ok()
    };
    after(
        " tokens) is too large to process. increase the physical batch size (current batch size: ",
    )
    .or_else(|| after(" tokens) is larger than the max context size ("))
    .or_else(|| {
        after(" tokens) exceeds the available context size (").map(|size| size.saturating_sub(1))
    })
}

/// What one item of the original input is.
enum Item {
    /// Text, which may be tokenized and cut; its tokens as the model
    /// makes them (with and without the special tokens) once asked, kept
    /// across retries.
    Text {
        text: String,
        full: Option<Vec<i64>>,
        plain: Option<Vec<i64>>,
    },
    /// A list, which is kept.
    Kept(Value),
}

/// The items of the original input and how they are put together again.
struct Shortening {
    /// `None` when the input holds anything but text and lists: it is not
    /// cut.
    items: Option<Vec<Item>>,
    /// Whether the input was one text (then one item gives the input).
    single: bool,
}

impl Shortening {
    fn new(input: &Value) -> Self {
        let item = |value: &Value| match value {
            Value::String(text) => Some(Item::Text {
                text: text.clone(),
                full: None,
                plain: None,
            }),
            Value::Array(_) => Some(Item::Kept(value.clone())),
            _ => None,
        };
        match input {
            Value::String(_) => Self {
                items: item(input).map(|item| vec![item]),
                single: true,
            },
            // A list of whole numbers is one item of tokens (S-15.31).
            Value::Array(list) if list.iter().all(Value::is_i64) => Self {
                items: Some(vec![Item::Kept(input.clone())]),
                single: false,
            },
            Value::Array(list) => Self {
                items: list.iter().map(item).collect(),
                single: false,
            },
            _ => Self {
                items: None,
                single: false,
            },
        }
    }

    /// The input cut to `limit` tokens, or `None` when nothing was cut or
    /// a tokenize call failed.
    async fn cut(&mut self, gate: &Gate, name: &str, limit: usize) -> Option<Value> {
        let single = self.single;
        let items = self.items.as_mut()?;
        let mut cut_any = false;
        let mut out = Vec::with_capacity(items.len());
        for item in items.iter_mut() {
            match item {
                Item::Kept(value) => out.push(value.clone()),
                Item::Text { text, full, plain } => {
                    match cut_text(gate, name, (text, full, plain), limit).await? {
                        Some(tokens) => {
                            cut_any = true;
                            out.push(json!(tokens));
                        }
                        None => out.push(Value::String(text.clone())),
                    }
                }
            }
        }
        if !cut_any {
            return None;
        }
        if single {
            out.pop()
        } else {
            Some(Value::Array(out))
        }
    }
}

/// The text cut to `limit` tokens: `Some(Some(tokens))` when it was cut,
/// `Some(None)` when it is kept as it is, `None` when a tokenize call
/// failed.
async fn cut_text(
    gate: &Gate,
    name: &str,
    (text, full, plain): (&str, &mut Option<Vec<i64>>, &mut Option<Vec<i64>>),
    limit: usize,
) -> Option<Option<Vec<i64>>> {
    // The shortcut: ASCII text no longer than the limit less 8 is kept.
    if text.is_ascii() && text.len() + 8 <= limit {
        return Some(None);
    }
    if full.is_none() {
        *full = Some(tokenize(gate, name, text, true).await?);
    }
    let all = full.as_deref().unwrap_or_default();
    if all.len() <= limit {
        return Some(None);
    }
    if plain.is_none() {
        *plain = Some(tokenize(gate, name, text, false).await?);
    }
    let bare = plain.as_deref().unwrap_or_default();
    let special = all.len().saturating_sub(bare.len());
    // The plain tokens must appear inside the full ones, starting at a
    // position from 0 up to the number of special tokens.
    let at = (0..=special).find(|&at| all.get(at..at + bare.len()) == Some(bare));
    match at {
        Some(at) if limit > special => {
            let mut tokens = all[..at].to_vec();
            tokens.extend_from_slice(&bare[..limit - special]);
            tokens.extend_from_slice(&all[at + bare.len()..]);
            Some(Some(tokens))
        }
        _ => Some(None),
    }
}

/// `text` as the model makes tokens of it, `special` for its special
/// tokens; `None` when the call failed.
async fn tokenize(gate: &Gate, name: &str, text: &str, special: bool) -> Option<Vec<i64>> {
    let (upstream, _) = ready(&gate.models, name).ok()?;
    let asked = json!({"content": text, "add_special": special});
    let (status, answer) = step(&gate.chat, &upstream, TOKENIZE, &asked, STEP_LIMIT).await?;
    if !(200..=299).contains(&status) {
        return None;
    }
    answer
        .get("tokens")?
        .as_array()?
        .iter()
        .map(Value::as_i64)
        .collect()
}
