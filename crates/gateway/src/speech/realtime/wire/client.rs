//! Reading a client event (C-9.2), refusing it with S-23.10's code,
//! `param` and message when it is wrong. Ported from Vinnie's
//! `wire/client.rs`. Where the spec is silent, Vinnie's answers stand
//! (decision 625, question 6): a field of the wrong kind is
//! `invalid_field`, and an `event_id` that is not a non-empty string is
//! answered with `"event_id": null`.

use serde_json::{Map, Value};

use super::vocabulary::{
    AUDIO_RATE, AUDIO_TYPE, ClientError, ClientEvent, Correlation, HYPOTHESIS_INCLUDE, MODEL,
    SESSION_TYPE, SessionPatch,
};

/// Reads the client event `text`, or the refusal it gets.
pub(in crate::speech) fn parse(text: &str) -> Result<ClientEvent, ClientError> {
    let not_json = || {
        ClientError::new(
            "invalid_json",
            "The client event is not valid JSON",
            None,
            Correlation::Omitted,
        )
    };
    let value: Value = serde_json::from_str(text).map_err(|_| not_json())?;
    let object = value.as_object().ok_or_else(not_json)?;
    let correlation = correlation(object)?;
    match required_string(object, "type", "type", &correlation)? {
        "session.update" => parse_update(object, &correlation),
        "input_audio_buffer.append" => parse_append(object, &correlation),
        "input_audio_buffer.commit" => parse_empty(object, &correlation, true),
        "input_audio_buffer.clear" => parse_empty(object, &correlation, false),
        unsupported => Err(ClientError::new(
            "unsupported_event_type",
            format!("Unsupported client event type {unsupported}"),
            Some("type"),
            correlation,
        )),
    }
}

fn correlation(object: &Map<String, Value>) -> Result<Correlation, ClientError> {
    match object.get("event_id") {
        None => Ok(Correlation::Omitted),
        Some(Value::String(id)) if !id.is_empty() => Ok(Correlation::Client(id.clone())),
        Some(_) => Err(ClientError::new(
            "invalid_event_id",
            "event_id must be a string",
            Some("event_id"),
            Correlation::Null,
        )),
    }
}

fn client_id(correlation: &Correlation) -> Option<String> {
    match correlation {
        Correlation::Client(id) => Some(id.clone()),
        Correlation::Omitted | Correlation::Null => None,
    }
}

fn required_string<'a>(
    object: &'a Map<String, Value>,
    field: &str,
    path: &str,
    correlation: &Correlation,
) -> Result<&'a str, ClientError> {
    match object.get(field) {
        Some(Value::String(value)) => Ok(value),
        Some(_) => Err(ClientError::new(
            "invalid_field",
            format!("{path} must be a string"),
            Some(path),
            correlation.clone(),
        )),
        None => Err(ClientError::new(
            "missing_required_field",
            format!("Missing required field {path}"),
            Some(path),
            correlation.clone(),
        )),
    }
}

/// Refuses the first field of `object` not in `allowed`, its path
/// starting with `prefix`.
fn reject_unknown(
    object: &Map<String, Value>,
    allowed: &[&str],
    prefix: &str,
    correlation: &Correlation,
) -> Result<(), ClientError> {
    match object
        .keys()
        .find(|field| !allowed.contains(&field.as_str()))
    {
        Some(field) => {
            let path = format!("{prefix}{field}");
            Err(ClientError::new(
                "unknown_field",
                format!("Unknown field {path}"),
                Some(&path),
                correlation.clone(),
            ))
        }
        None => Ok(()),
    }
}

fn object_at<'a>(
    value: &'a Value,
    path: &str,
    correlation: &Correlation,
) -> Result<&'a Map<String, Value>, ClientError> {
    value.as_object().ok_or_else(|| {
        ClientError::new(
            "invalid_field",
            format!("{path} must be an object"),
            Some(path),
            correlation.clone(),
        )
    })
}

fn parse_append(
    object: &Map<String, Value>,
    correlation: &Correlation,
) -> Result<ClientEvent, ClientError> {
    reject_unknown(object, &["type", "audio", "event_id"], "", correlation)?;
    let audio = required_string(object, "audio", "audio", correlation)?.to_owned();
    Ok(ClientEvent::Append {
        event_id: client_id(correlation),
        audio,
    })
}

fn parse_empty(
    object: &Map<String, Value>,
    correlation: &Correlation,
    commit: bool,
) -> Result<ClientEvent, ClientError> {
    reject_unknown(object, &["type", "event_id"], "", correlation)?;
    let event_id = client_id(correlation);
    Ok(if commit {
        ClientEvent::Commit { event_id }
    } else {
        ClientEvent::Clear { event_id }
    })
}

fn parse_update(
    object: &Map<String, Value>,
    correlation: &Correlation,
) -> Result<ClientEvent, ClientError> {
    reject_unknown(object, &["type", "session", "event_id"], "", correlation)?;
    let session = object.get("session").ok_or_else(|| {
        ClientError::new(
            "missing_required_field",
            "Missing required field session",
            Some("session"),
            correlation.clone(),
        )
    })?;
    let session = object_at(session, "session", correlation)?;
    reject_unknown(
        session,
        &["type", "audio", "include"],
        "session.",
        correlation,
    )?;
    if required_string(session, "type", "session.type", correlation)? != SESSION_TYPE {
        return Err(ClientError::new(
            "unsupported_session_type",
            "Only transcription sessions are supported",
            Some("session.type"),
            correlation.clone(),
        ));
    }
    let prompt = match session.get("audio") {
        Some(audio) => parse_audio(audio, correlation)?,
        None => None,
    };
    let hypothesis = session
        .get("include")
        .map(|include| parse_include(include, correlation))
        .transpose()?;
    Ok(ClientEvent::SessionUpdate {
        event_id: client_id(correlation),
        patch: SessionPatch { prompt, hypothesis },
    })
}

/// `session.audio`: only `null` noise reduction and turn detection, 24 kHz
/// PCM; gives the prompt when one is set.
fn parse_audio(value: &Value, correlation: &Correlation) -> Result<Option<String>, ClientError> {
    let audio = object_at(value, "session.audio", correlation)?;
    reject_unknown(audio, &["input"], "session.audio.", correlation)?;
    let Some(input) = audio.get("input") else {
        return Ok(None);
    };
    let input = object_at(input, "session.audio.input", correlation)?;
    reject_unknown(
        input,
        &[
            "format",
            "noise_reduction",
            "transcription",
            "turn_detection",
        ],
        "session.audio.input.",
        correlation,
    )?;
    for (field, code, message) in [
        (
            "noise_reduction",
            "unsupported_noise_reduction",
            "Only null noise reduction is supported",
        ),
        (
            "turn_detection",
            "unsupported_turn_detection",
            "Only null turn detection is supported",
        ),
    ] {
        if input.get(field).is_some_and(|value| !value.is_null()) {
            let path = format!("session.audio.input.{field}");
            return Err(ClientError::new(
                code,
                message,
                Some(&path),
                correlation.clone(),
            ));
        }
    }
    if let Some(format) = input.get("format") {
        parse_format(format, correlation)?;
    }
    input
        .get("transcription")
        .map(|transcription| parse_transcription(transcription, correlation))
        .transpose()
        .map(Option::flatten)
}

fn parse_format(value: &Value, correlation: &Correlation) -> Result<(), ClientError> {
    let format = object_at(value, "session.audio.input.format", correlation)?;
    reject_unknown(
        format,
        &["type", "rate"],
        "session.audio.input.format.",
        correlation,
    )?;
    let refused = |message: &str, field: &str| {
        Err(ClientError::new(
            "unsupported_audio_format",
            message,
            Some(&format!("session.audio.input.format.{field}")),
            correlation.clone(),
        ))
    };
    if format
        .get("type")
        .is_some_and(|kind| kind.as_str() != Some(AUDIO_TYPE))
    {
        return refused("Only audio/pcm is supported", "type");
    }
    if format
        .get("rate")
        .is_some_and(|rate| rate.as_u64() != Some(u64::from(AUDIO_RATE)))
    {
        return refused("Only 24 kHz PCM audio is supported", "rate");
    }
    Ok(())
}

fn parse_transcription(
    value: &Value,
    correlation: &Correlation,
) -> Result<Option<String>, ClientError> {
    let transcription = object_at(value, "session.audio.input.transcription", correlation)?;
    let refused = |code: &'static str, message: &str, field: &str| {
        ClientError::new(
            code,
            message,
            Some(&format!("session.audio.input.transcription.{field}")),
            correlation.clone(),
        )
    };
    for (field, code, message) in [
        (
            "language",
            "unsupported_language",
            "A transcription language is not supported",
        ),
        (
            "logprobs",
            "unsupported_logprobs",
            "Transcription logprobs are not supported",
        ),
        (
            "keywords",
            "unsupported_keywords",
            "Transcription keywords are not supported",
        ),
        (
            "delay_ms",
            "unsupported_delay",
            "Transcription delay is not supported",
        ),
    ] {
        if transcription.contains_key(field) {
            return Err(refused(code, message, field));
        }
    }
    reject_unknown(
        transcription,
        &["model", "prompt"],
        "session.audio.input.transcription.",
        correlation,
    )?;
    if transcription
        .get("model")
        .is_some_and(|model| model.as_str() != Some(MODEL))
    {
        return Err(refused(
            "unsupported_model",
            "Only realtime-transcribe is supported",
            "model",
        ));
    }
    match transcription.get("prompt") {
        None => Ok(None),
        Some(Value::String(prompt)) => Ok(Some(prompt.clone())),
        Some(_) => Err(refused(
            "invalid_prompt",
            "Transcription prompt must be a string",
            "prompt",
        )),
    }
}

/// `session.include`: `[]` turns the hypothesis event off, the hypothesis
/// value alone turns it on.
fn parse_include(value: &Value, correlation: &Correlation) -> Result<bool, ClientError> {
    let refused = |code: &'static str, message: String| {
        ClientError::new(code, message, Some("session.include"), correlation.clone())
    };
    let values = value.as_array().ok_or_else(|| {
        refused(
            "invalid_include",
            "session.include must be an array".to_owned(),
        )
    })?;
    let tokens = values.iter().map(Value::as_str).collect::<Vec<_>>();
    let message = match tokens.as_slice() {
        [] => return Ok(false),
        [Some(HYPOTHESIS_INCLUDE)] => return Ok(true),
        _ => match tokens
            .iter()
            .find(|token| **token != Some(HYPOTHESIS_INCLUDE))
        {
            Some(token) => format!(
                "Unsupported include value {}",
                token.unwrap_or("<non-string>")
            ),
            None => "session.include repeats an include value".to_owned(),
        },
    };
    Err(refused("unsupported_include", message))
}

#[cfg(test)]
#[path = "client-tests.rs"]
mod tests;
