//! The files a load starts its model server with: a file on this computer
//! as found (checked against its `sha256` pin first when it has one,
//! S-18.37), a Hugging Face model's files downloaded when missing (S-18),
//! the file of an `https` link with a pin, used when a copy matches its pin
//! and downloaded otherwise (S-18.37), or an Ollama tag's links (S-19.12),
//! its manifest read again first (S-19.46). Split from [`super`] to keep
//! each file under 500 lines.

use std::path::PathBuf;

use axum::http::StatusCode;

use super::Loads;
use crate::download::link::{Pinned, check_path};
use crate::download::{self, Place, TOKEN_REJECTED, What};
use crate::hf::Whose;
use crate::http::error::{ApiError, ErrorType};
use crate::library::target::{Source, Target};
use crate::llama::load::Outcome;
use crate::llama::server::CANCELLED;

/// 400 `hf_token_rejected` (S-17.7): Hugging Face refused the token, and
/// the read without it failed too.
pub(super) fn token_rejected() -> ApiError {
    ApiError::new(
        StatusCode::BAD_REQUEST,
        ErrorType::InvalidRequest,
        "hf_token_rejected",
        TOKEN_REJECTED.to_owned(),
    )
}

impl Loads {
    /// The model file and projector `target`'s load starts with, on the
    /// load's thread; a download uses `whose` Hugging Face token (S-10.30,
    /// S-18.13). Else how the load ended.
    pub(super) fn files(
        &self,
        target: &Target,
        whose: &Whose,
    ) -> Result<(PathBuf, Option<PathBuf>), Outcome> {
        let name = &target.name;
        let failed = |reason: String| {
            let reason = format!("model \"{name}\": {reason}");
            self.loader.fail(name, &reason);
            Err(Outcome::Failed(reason))
        };
        // The token now: one an apply saved is used from this load on.
        let token = whose.token(&self.hub.own_token);
        let place = Place {
            models_dir: &self.hub.models_dir,
            hf_base_url: &self.hub.base_url,
            token: token.as_deref(),
            advice: whose.advice(),
        };
        let fetched = |what: What<'_>| match download::for_load(&place, &self.loader, name, what) {
            Ok(file) => Ok((file, target.projector.clone())),
            Err(reason) if reason == CANCELLED => Err(Outcome::Cancelled),
            Err(reason) if reason == TOKEN_REJECTED => Err(Outcome::TokenRejected),
            Err(reason) => Err(Outcome::Failed(format!("model \"{name}\": {reason}"))),
        };
        let model = &target.model;
        match (&target.file, &target.source) {
            (_, Source::Ollama(tag)) => {
                match crate::llama::links::prepare(&self.hub.ollama_links, tag) {
                    Ok(made) => Ok((made.model, made.projector)),
                    Err(reason) => failed(reason.to_string()),
                }
            }
            // A copy on the computer is checked against its pin there.
            (_, Source::Link) => match model.sha256.as_deref() {
                Some(pin) => fetched(What::Link(Pinned {
                    link: &model.source,
                    pin,
                })),
                None => failed("an https source needs a sha256 pin".to_owned()),
            },
            (Some(file), Source::File) if model.sha256.is_some() => {
                let pin = model.sha256.as_deref().unwrap_or_default();
                // An unload stops the check at once (S-18.2).
                let stop = || self.loader.models.is_cancelled(name);
                match check_path(file, &model.source, pin, &stop) {
                    Ok(()) => Ok((file.clone(), target.projector.clone())),
                    Err(reason) if reason == CANCELLED => {
                        self.loader.models.cancelled(name, false);
                        Err(Outcome::Cancelled)
                    }
                    Err(reason) => failed(reason),
                }
            }
            (Some(file), _) => Ok((file.clone(), target.projector.clone())),
            (None, Source::Hub(source)) => fetched(What::Hub(source)),
            // Refused before the load began (`check_files`).
            (None, _) => Err(Outcome::Failed(format!("model \"{name}\": no file"))),
        }
    }
}
