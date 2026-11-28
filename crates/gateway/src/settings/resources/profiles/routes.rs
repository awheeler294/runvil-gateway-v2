//! The profile routes signed up (E-1.12), with their descriptions for
//! the OpenAPI document. Split from `profiles.rs` to keep it under 500
//! lines.

use linkme::distributed_slice;

use super::{OneAnswer, ProfileValues, RemoveResult, StagedAnswer, WriteResult};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, Parameter, RequestBody, Tag, piece, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::resources::named::staging_words;
use crate::settings::revision;
use crate::settings::stage::dry_run::{self, DryRunAnswer};

/// The words for one profile's path (E-2.2).
const ONE_PATH: &[Parameter] = &[piece(
    "name",
    "The profile's name, exactly as list_profiles gives it.",
    "work",
)];

/// The path `POST` adds to (whose `GET` is the contract's list, C-7.1).
const LIST: &str = "/admin/profiles";

/// One profile's path.
const ONE: &str = "/admin/profiles/{name}";

/// What the writes stage: a change to the running profile takes effect at
/// the next start (S-2.9).
const WRITE_MARKS: Marks = Marks {
    applies: Applies::Staged,
    restart: true,
    destructive: false,
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static ADD_PROFILE: Route = Route {
    method: "POST",
    pattern: LIST,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::post,
    lists_problems: true,
    doc: Operation {
        id: "add_profile",
        description: concat!(
            "Stages a new profile, its name and the models it loads at start-up in the body, at the end of the list, on top of the staged edit when there is one. \
             A name a profile already has (exactly) is 409 profile_exists. To choose the profile the next start uses, use switch_profile. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: &[],
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<ProfileValues>,
            example: include_str!("../../examples/add_profile-request.json"),
        }),
        answers: &[
            Answer {
                status: 201,
                description: "The profile is staged.",
                content: Content::Json {
                    schema: schema::<StagedAnswer>,
                    example: include_str!("../../examples/add_profile.json"),
                },
            },
            Answer {
                status: 200,
                description: "A dry run: nothing is staged; what the review would then show.",
                content: Content::Json {
                    schema: schema::<DryRunAnswer>,
                    example: include_str!("../../examples/add_profile-dry_run.json"),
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
static GET_PROFILE: Route = Route {
    method: "GET",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: super::get,
    lists_problems: true,
    doc: Operation {
        id: "get_profile",
        description: "Reads one profile, named exactly in the path, as it will be once the staged edit is applied, with pending, and running, the profile as in effect now (null when it does not run). \
            A profile the staged edit removes can still be read; no such profile is 404 profile_not_found. \
            It also gives the settings' revision (also in ETag) and changes nothing. To list the profiles, use list_profiles.",
        tag: Tag::Settings,
        marks: Marks::READ,
        path: ONE_PATH,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The profile.",
            content: Content::Json {
                schema: schema::<OneAnswer>,
                example: include_str!("../../examples/get_profile.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REPLACE_PROFILE: Route = Route {
    method: "PUT",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::put,
    lists_problems: true,
    doc: Operation {
        id: "replace_profile",
        description: concat!(
            "Stages the profile the path names replaced whole, on top of the staged edit when there is one; a change to the running profile takes effect at the next start. \
             A name in the body must be the profile's own (400 otherwise: profiles are not renamed; add a new one and remove this one); no such profile is 404 profile_not_found. ",
            staging_words!(),
            " To change a few keys only, use update_profile."
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: ONE_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<ProfileValues>,
            example: include_str!("../../examples/replace_profile-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The profile as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/replace_profile.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static UPDATE_PROFILE: Route = Route {
    method: "PATCH",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::patch,
    lists_problems: true,
    doc: Operation {
        id: "update_profile",
        description: concat!(
            "Stages a change to some keys of the profile the path names, on top of the staged edit when there is one, as a JSON merge patch: a key left out is unchanged, one set to null is removed, and models is replaced whole. \
             A name in the patch must be the profile's own (400 otherwise); no such profile is 404 profile_not_found. ",
            staging_words!()
        ),
        tag: Tag::Settings,
        marks: WRITE_MARKS,
        path: ONE_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<ProfileValues>,
            example: include_str!("../../examples/update_profile-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The profile as staged, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<WriteResult>,
                example: include_str!("../../examples/update_profile.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static REMOVE_PROFILE: Route = Route {
    method: "DELETE",
    pattern: ONE,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::delete,
    lists_problems: true,
    doc: Operation {
        id: "remove_profile",
        description: concat!(
            "Stages the removal of the profile the path names, on top of the staged edit when there is one; its models are untouched. \
             The saved choice of profile is left alone: when it names this one, the next start boots with no profile. No such profile is 404 profile_not_found. ",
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
                example: include_str!("../../examples/remove_profile.json"),
            },
        }],
    },
};
