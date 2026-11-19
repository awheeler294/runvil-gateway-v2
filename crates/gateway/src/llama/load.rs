//! Loading a start-up model once its file is on the computer (S-1.2,
//! S-1.3), and watching its model server while it is ready (S-1.18).
//!
//! While the model server starts, the model is `loading` (S-10.1), listed
//! in `loading_models`, and the progress summary is busy with
//! `Starting <name>` (S-10.23). Once it is ready, the model is listed in
//! `GET /v1/models` with the context and chat template its model server
//! reported. A failure is logged at error level and leaves the model
//! `failed` with the reason (S-1.3); the next model still loads. A ready
//! model whose model server exits is `failed` at once (S-1.18); starting it
//! again on the next request (S-1.17) is not built yet (LATER.md).

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use super::help;
use super::models::{Listing, Models, Upstream};
use super::port::Ports;
use super::server::{self, Launch, Limits, STOPPING, Server};
use super::template::{Template, Thinking};
use crate::progress::{Progress, Summary};
use crate::settings::LocalModel;

/// How often a ready model server is checked for having exited (S-1.18).
const WATCH_EVERY: Duration = Duration::from_millis(250);

/// How many lines of its last output are logged when a ready model server
/// exits (S-1.17).
const DIED_LINES: usize = 10;

/// What loading needs; one per Gateway.
#[derive(Debug)]
pub(crate) struct Loader {
    /// The model server logs folder (S-1.12).
    pub(crate) logs_dir: PathBuf,
    /// The ports handed to model servers (S-1.8, S-1.9).
    pub(crate) ports: Ports,
    /// The load time limits (S-1.11).
    pub(crate) limits: Limits,
    /// The models' states.
    pub(crate) models: Models,
    /// The progress summary (S-10.23).
    pub(crate) progress: Progress,
    /// The help of the model server program last read (S-11.13).
    pub(crate) help: help::Cache,
    /// The folder saved conversations go to (S-11.11): in the MVP
    /// `<home>/.runvil/gateway-v2/runtime/llama-slots` (PLAN.md, the
    /// owner's sprint-1 and sprint-2 answers).
    pub(crate) slots_dir: PathBuf,
}

impl Loader {
    /// Loads `model` from `file` with the model server `program`, on this
    /// thread, until it is ready or has failed.
    pub(crate) fn load(&self, program: &Path, model: &LocalModel, file: &Path) {
        let name = model.name.as_str();
        if self.models.is_stopping() {
            return;
        }
        self.models.loading(name);
        self.progress.set(Summary {
            busy: true,
            text: format!("Starting {name}"),
        });
        let help = self
            .help
            .get(program, |program| help::read(program, help::HELP_LIMIT));
        let slots = help::slots_folder(&help, &self.slots_dir);
        let mut build_options = help::flash_attention(&help);
        let flash_attention = !build_options.is_empty();
        build_options.extend(help::memory_formats(
            &help,
            flash_attention,
            model.key_format(),
            model.value_format(),
        ));
        build_options.extend(help::start_up_defaults(&help, slots.as_deref()));
        let launch = Launch {
            program,
            name,
            file,
            context: model.context,
            logs_dir: &self.logs_dir,
            ports: &self.ports,
            limits: self.limits,
            build_options: &build_options,
        };
        let started = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| {
                format!("model \"{name}\": cannot start the load's async runtime ({error})")
            })
            .and_then(|runtime| runtime.block_on(server::start(&launch, &self.models)));
        match started {
            Ok(started) => {
                let listing = Listing {
                    context: started.context.or(model.context),
                    thinking: Thinking::of(model.thinking.as_deref(), started.template.as_deref()),
                };
                if listing.context.is_none() {
                    tracing::warn!(
                        "model \"{name}\": its context is unknown, so /v1/models does not list it"
                    );
                }
                let upstream = Upstream {
                    port: started.port,
                    key: started.key.clone(),
                    template: started.template.as_deref().map(Template::read),
                };
                self.models.ready(name, listing, upstream);
                watch(self.models.clone(), name.to_owned(), started.server);
            }
            Err(reason) if reason == STOPPING => {}
            Err(reason) => self.fail(name, &reason),
        }
        self.progress.set(Summary::default());
    }

    /// Logs `reason` at error level and leaves `name` `failed` with it
    /// (S-1.3).
    pub(crate) fn fail(&self, name: &str, reason: &str) {
        tracing::error!("{reason}");
        self.models.failed(name, reason);
    }
}

/// Watches the ready model server `server` of `name` on a thread of its
/// own until it exits or is stopped. An exit the Gateway did not ask for is
/// logged with its last output and leaves the model `failed` (S-1.18).
fn watch(models: Models, name: String, server: Arc<Server>) {
    let watched = name.clone();
    let watching = thread::Builder::new()
        .name("llama-watch".to_owned())
        .spawn(move || {
            loop {
                thread::sleep(WATCH_EVERY);
                if models.is_stopping() || server.was_stopped() {
                    return;
                }
                if let Some(status) = server.exited() {
                    // A stop that came after the check above is not a crash.
                    if models.is_stopping() || server.was_stopped() {
                        return;
                    }
                    let mut text = format!(
                        "model \"{name}\": llama-server exited unexpectedly ({status}). Last output:"
                    );
                    for line in server.output().last(DIED_LINES) {
                        text.push('\n');
                        text.push_str(&line);
                    }
                    tracing::warn!("{text}");
                    models.died(&name, &server);
                    return;
                }
            }
        });
    if let Err(error) = watching {
        tracing::warn!("cannot watch the model server of \"{watched}\": {error}");
    }
}
