//! Reading what a ready model server reports in its `/props` (S-6.6,
//! S-9.2): a split of [`super`] (its file would pass 500 lines).

use super::{HEALTH_EVERY, client};

/// How many times `/props` is asked before giving up.
const PROPS_TRIES: usize = 3;

/// The context size and chat template a ready model server reports in its
/// `/props` (`default_generation_settings.n_ctx`, `chat_template`), asked
/// up to [`PROPS_TRIES`] times, [`HEALTH_EVERY`] apart, each within
/// [`super::HEALTH_LIMIT`]. When it still cannot be read, a warning naming the
/// model is logged and both are `None`.
pub(super) async fn props(name: &str, port: u16, key: &str) -> (Option<u32>, Option<String>) {
    let mut reason = String::new();
    for try_number in 1..=PROPS_TRIES {
        if try_number > 1 {
            tokio::time::sleep(HEALTH_EVERY).await;
        }
        match props_once(port, key).await {
            Ok(bytes) => return read_props(&bytes),
            Err(why) => reason = why,
        }
    }
    tracing::warn!(
        "model \"{name}\": could not read llama-server's /props ({reason}); its context and chat template are unknown"
    );
    (None, None)
}

/// One ask of `/props`: its body, or why not.
async fn props_once(port: u16, key: &str) -> Result<Vec<u8>, String> {
    let client = client()?;
    let url = format!("http://127.0.0.1:{port}/props");
    let answer = client
        .get(&url)
        .bearer_auth(key)
        .send()
        .await
        .map_err(|error| error.to_string())?;
    let status = answer.status();
    if !status.is_success() {
        return Err(format!("it answered {}", status.as_u16()));
    }
    let bytes = answer.bytes().await.map_err(|error| error.to_string())?;
    Ok(bytes.to_vec())
}

/// [`props`]'s reading of the body `bytes`.
pub(crate) fn read_props(bytes: &[u8]) -> (Option<u32>, Option<String>) {
    let Ok(value) = serde_json::from_slice::<serde_json::Value>(bytes) else {
        return (None, None);
    };
    let context = value["default_generation_settings"]["n_ctx"]
        .as_u64()
        .and_then(|n| u32::try_from(n).ok())
        .filter(|n| *n > 0);
    let template = value["chat_template"]
        .as_str()
        .filter(|template| !template.is_empty())
        .map(str::to_owned);
    (context, template)
}
