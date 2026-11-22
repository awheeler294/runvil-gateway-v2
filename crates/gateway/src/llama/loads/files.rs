//! The files a load starts its model server with: a file on this computer
//! as found, a Hugging Face model's files downloaded when missing (S-18),
//! or an Ollama tag's links (S-19.12), its manifest read again first
//! (S-19.46). Split from [`super`] to keep each file under 500 lines.

use std::path::PathBuf;

use super::Loads;
use crate::download::{self, Place};
use crate::library::target::{Source, Target};
use crate::llama::load::Outcome;
use crate::llama::server::CANCELLED;

impl Loads {
    /// The model file and projector `target`'s load starts with, on the
    /// load's thread; `own_token` lets a download use the Gateway's own
    /// Hugging Face token. Else how the load ended.
    pub(super) fn files(
        &self,
        target: &Target,
        own_token: bool,
    ) -> Result<(PathBuf, Option<PathBuf>), Outcome> {
        let name = &target.name;
        match (&target.file, &target.source) {
            (_, Source::Ollama(tag)) => {
                match crate::llama::links::prepare(&self.hub.ollama_links, tag) {
                    Ok(made) => Ok((made.model, made.projector)),
                    Err(reason) => {
                        let reason = format!("model \"{name}\": {reason}");
                        self.loader.fail(name, &reason);
                        Err(Outcome::Failed(reason))
                    }
                }
            }
            (Some(file), _) => Ok((file.clone(), target.projector.clone())),
            (None, Source::Hub(source)) => {
                let place = Place {
                    models_dir: &self.hub.models_dir,
                    hf_base_url: &self.hub.base_url,
                    token: self.hub.own_token.as_deref().filter(|_| own_token),
                };
                match download::for_load(&place, &self.loader, name, source) {
                    Ok(file) => Ok((file, target.projector.clone())),
                    Err(reason) if reason == CANCELLED => Err(Outcome::Cancelled),
                    Err(reason) => Err(Outcome::Failed(format!("model \"{name}\": {reason}"))),
                }
            }
            // Refused before the load began (`check_files`).
            (None, _) => Err(Outcome::Failed(format!("model \"{name}\": no file"))),
        }
    }
}
