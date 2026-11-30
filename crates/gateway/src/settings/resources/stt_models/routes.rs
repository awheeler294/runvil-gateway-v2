//! The live transcription model entry routes signed up (E-1.13), with
//! their descriptions for the OpenAPI document. Split from `stt_models.rs`
//! as the online model entries' are.

use linkme::distributed_slice;

use super::{ReadAnswer, RemoveResult, StagedAnswer, SttModelValues, WriteResult};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, Parameter, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::resources::named::staging_words;
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, DryRunAnswer};

/// The routes' path.
const PATH: &str = "/admin/stt-models";

/// What the writes stage: speech models take effect at the next start
/// (S-2.9, S-23.5).
const WRITE_MARKS: Marks = Marks {
    applies: Applies::Staged,
    restart: true,
    destructive: false,
};

/// `?name=` on a read (E-1.13).
const NAME_READ: Parameter = Parameter {
    name: "name",
    description: "One entry's name, exactly as written, to read only it (with how it runs now); left out, every entry is listed.",
    required: false,
    schema: schema::<String>,
    example: "whisper-base-en",
};

/// `?name=` on a write to one entry (E-1.13).
const NAME_WRITE: Parameter = Parameter {
    name: "name",
    description: "The entry's name, exactly as written.",
    required: true,
    schema: schema::<String>,
    example: "whisper-base-en",
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LIST: Route = Route {
    method: "GET",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: super::get,
    lists_problems: true,
    doc: Operation {
        id: "list_stt_models",
        description: "Lists the live transcription model entries ([[stt_model]]) in file order, each as it will be once the staged edit is applied, with pending: added, changed or removed against what runs now, or null. \
            An entry the staged edit removes is listed last, as removed. \
            With ?name=, answers that one entry and running, the entry as in effect now (null when it does not run); no such entry is 404 stt_model_not_found. \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Search,
        marks: Marks::READ,
        path: &[],
        query: &[NAME_READ],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The entries, or the one named.",
            content: Content::Json {
                schema: schema::<ReadAnswer>,
                example: include_str!("../../examples/list_stt_models.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ADD: Route = Route {
    method: "POST",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::post,
    lists_problems: true,
    doc: Operation {
        id: "add_stt_model",
        description: concat!(
            "Stages a new live transcription model entry, its name in the body (not ?name=), at the end of the list, on top of the staged edit when there is one; a name any model entry already has is 409 stt_model_exists. ",
            staging_words!()
        ),
        tag: Tag::Search,
        marks: WRITE_MARKS,
        path: &[],
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<SttModelValues>,
            example: include_str!("../../examples/add_stt_model-request.json"),
        }),
        answers: &[
            Answer {
                status: 201,
                description: "The entry is staged.",
                content: Content::Json {
                    schema: schema::<StagedAnswer>,
                    example: include_str!("../../examples/add_stt_model.json"),
                },
            },
            Answer {
                status: 200,
                description: "A dry run: nothing is staged; what the review would then show.",
                content: Content::Json {
                    schema: schema::<DryRunAnswer>,
                    example: include_str!("../../examples/add_stt_model-dry_run.json"),
                },
            },
        ],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REPLACE: Route = Route {
    method: "PUT",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::put,
    lists_problems: true,
    doc: Operation {
        id: "replace_stt_model",
        description: concat!(
            "Stages the live transcription model entry ?name= names replaced whole, on top of the staged edit when there is one: a key left out returns to its default. \
             A name in the body must be the entry's own (400 otherwise: entries are not renamed); no such entry is 404 stt_model_not_found. ",
            staging_words!()
        ),
        tag: Tag::Search,
        marks: WRITE_MARKS,
        path: &[],
        query: &[NAME_WRITE, revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<SttModelValues>,
            example: include_str!("../../examples/replace_stt_model-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The entry as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/replace_stt_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static UPDATE: Route = Route {
    method: "PATCH",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::patch,
    lists_problems: true,
    doc: Operation {
        id: "update_stt_model",
        description: concat!(
            "Stages a change to some keys of the live transcription model entry ?name= names, on top of the staged edit when there is one, as a JSON merge patch: a key left out is unchanged, one set to null returns to its default. \
             A name in the patch must be the entry's own (400 otherwise); no such entry is 404 stt_model_not_found. ",
            staging_words!()
        ),
        tag: Tag::Search,
        marks: WRITE_MARKS,
        path: &[],
        query: &[NAME_WRITE, revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<SttModelValues>,
            example: include_str!("../../examples/update_stt_model-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The entry as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/update_stt_model.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REMOVE: Route = Route {
    method: "DELETE",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::delete,
    lists_problems: true,
    doc: Operation {
        id: "remove_stt_model",
        description: concat!(
            "Stages the removal of the live transcription model entry ?name= names, on top of the staged edit when there is one, with its name from every profile's models; a profile left with a final speech model and no interim one is refused (422 config_write_rejected), so remove the final one first. \
             No such entry is 404 stt_model_not_found. ",
            staging_words!()
        ),
        tag: Tag::Search,
        marks: WRITE_MARKS,
        path: &[],
        query: &[NAME_WRITE, revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "What is staged as removed, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<RemoveResult>,
                example: include_str!("../../examples/remove_stt_model.json"),
            },
        }],
    },
};
