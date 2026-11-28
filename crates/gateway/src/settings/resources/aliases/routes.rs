//! The alias routes signed up (E-1.11), with their descriptions for the
//! OpenAPI document. Split from `aliases.rs` to keep it under 500 lines.

use linkme::distributed_slice;

use super::{AliasValues, ListAnswer, OneAnswer, RemoveResult, StagedAnswer, WriteResult};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, Parameter, RequestBody, Tag, piece, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::resources::named::staging_words;
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, DryRunAnswer};

/// The words for one alias's path (E-2.2).
const ONE_PATH: &[Parameter] = &[piece(
    "name",
    "The alias's name, as list_aliases gives it; spaces and letter case are ignored.",
    "code",
)];

/// The list's path.
const LIST: &str = "/admin/aliases";

/// One alias's path.
const ONE: &str = "/admin/aliases/{name}";

/// What the writes stage: aliases take effect at the apply (S-9.12).
const WRITE_MARKS: Marks = Marks {
    applies: Applies::Staged,
    restart: false,
    destructive: false,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static LIST_ALIASES: Route = Route {
    method: "GET",
    pattern: LIST,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: super::list,
    lists_problems: true,
    doc: Operation {
        id: "list_aliases",
        description: "Lists the aliases ([[alias]]: extra names for models) in file order, each as it will be once the staged edit is applied, with pending: added, changed or removed against what runs now, or null. \
            An alias the staged edit removes is listed last, as removed. \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The aliases.",
            content: Content::Json {
                schema: schema::<ListAnswer>,
                example: include_str!("../../examples/list_aliases.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ADD_ALIAS: Route = Route {
    method: "POST",
    pattern: LIST,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::post,
    lists_problems: true,
    doc: Operation {
        id: "add_alias",
        description: concat!(
            "Stages a new alias, its name and the model it stands for in the body, at the end of the list, on top of the staged edit when there is one. \
             A name an alias already has (spaces and letter case ignored) is 409 alias_exists; a name a model has is refused by the alias checks. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<AliasValues>,
            example: include_str!("../../examples/add_alias-request.json"),
        }),
        answers: &[
            Answer {
                status: 201,
                description: "The alias is staged.",
                content: Content::Json {
                    schema: schema::<StagedAnswer>,
                    example: include_str!("../../examples/add_alias.json"),
                },
            },
            Answer {
                status: 200,
                description: "A dry run: nothing is staged; what the review would then show.",
                content: Content::Json {
                    schema: schema::<DryRunAnswer>,
                    example: include_str!("../../examples/add_alias-dry_run.json"),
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
static GET_ALIAS: Route = Route {
    method: "GET",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: super::get,
    lists_problems: true,
    doc: Operation {
        id: "get_alias",
        description: "Reads one alias, named in the path (spaces and letter case ignored), as it will be once the staged edit is applied, with pending, and running, the alias as in effect now (null when it does not run). \
            An alias the staged edit removes can still be read; no such alias is 404 alias_not_found. \
            It also gives the settings' revision (also in ETag) and changes nothing.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: ONE_PATH,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The alias.",
            content: Content::Json {
                schema: schema::<OneAnswer>,
                example: include_str!("../../examples/get_alias.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REPLACE_ALIAS: Route = Route {
    method: "PUT",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::put,
    lists_problems: true,
    doc: Operation {
        id: "replace_alias",
        description: concat!(
            "Stages the alias the path names replaced whole, on top of the staged edit when there is one. \
             A name in the body must be the alias's own (400 otherwise: aliases are not renamed; add a new one and remove this one); no such alias is 404 alias_not_found. ",
            staging_words!(),
            " To change a few keys only, use update_alias."
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: ONE_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<AliasValues>,
            example: include_str!("../../examples/replace_alias-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The alias as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/replace_alias.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static UPDATE_ALIAS: Route = Route {
    method: "PATCH",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::patch,
    lists_problems: true,
    doc: Operation {
        id: "update_alias",
        description: concat!(
            "Stages a change to some keys of the alias the path names, on top of the staged edit when there is one, as a JSON merge patch: a key left out is unchanged, one set to null is removed. \
             A name in the patch must be the alias's own (400 otherwise); no such alias is 404 alias_not_found. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: ONE_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<AliasValues>,
            example: include_str!("../../examples/update_alias-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The alias as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/update_alias.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REMOVE_ALIAS: Route = Route {
    method: "DELETE",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::delete,
    lists_problems: true,
    doc: Operation {
        id: "remove_alias",
        description: concat!(
            "Stages the removal of the alias the path names, on top of the staged edit when there is one; the model it stands for is untouched. No such alias is 404 alias_not_found. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: ONE_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "What is staged as removed, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<RemoveResult>,
                example: include_str!("../../examples/remove_alias.json"),
            },
        }],
    },
};
