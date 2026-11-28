//! One connection's routes signed up (E-1.10), with their descriptions
//! for the OpenAPI document. Split from `one.rs`, since routes are signed
//! up only in a routes.rs.

use linkme::distributed_slice;

use super::{OneAnswer, PatchBody, PatchResult};
use crate::http::registry::operation::{
    Answer, Applies, Content, Marks, Operation, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};
use crate::settings::resources::endpoints::routes::ID_PATH;
use crate::settings::resources::named::staging_words;
use crate::settings::revision;
use crate::settings::stage::dry_run;

/// The routes' path.
const PATH: &str = "/admin/endpoints/{id}";

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static GET: Route = Route {
    method: "GET",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Read,
    handler: super::get_one,
    lists_problems: true,
    doc: Operation {
        id: "get_endpoint",
        description: "Reads one provider connection ([[endpoint]]) as it will be once the staged edit is applied: its protocol, address, the online models it serves, its headers with each value as \"***\", and its key only as status (set, missing or reenter) and hint, never the key itself. \
            pending says how it differs from what runs now (added, changed, removed or null), and running is the connection as in effect now (null when it does not run). \
            No such connection is 404 endpoint_not_found. \
            It also gives the settings' revision (also in ETag), which a write sends back, and changes nothing.",
        tag: Tag::Online,
        marks: Marks::READ,
        path: ID_PATH,
        query: &[],
        headers: &[],
        body: None,
        answers: &[Answer {
            status: 200,
            description: "The connection.",
            content: Content::Json {
                schema: schema::<OneAnswer>,
                example: include_str!("../../../examples/get_endpoint.json"),
            },
        }],
    },
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PATCH: Route = Route {
    method: "PATCH",
    pattern: PATH,
    access: Access::ThisComputerKeyOrCookie,
    scope: Scope::Stage,
    handler: super::patch_one,
    lists_problems: true,
    doc: Operation {
        id: "update_endpoint",
        description: concat!(
            "Stages a change to some keys of one provider connection, on top of the staged edit when there is one, as a JSON merge patch: a key left out is unchanged, one set to null is removed, and headers merge (\"***\" keeps a header's value). \
             The id cannot change; a new base_url clears the saved key unless the same patch sends new api_key text, and addresses on this computer or the home network can only be written in gateway.toml by hand. \
             No such connection is 404 endpoint_not_found. ",
            staging_words!()
        ),
        tag: Tag::Online,
        marks: Marks {
            applies: Applies::Staged,
            restart: false,
            destructive: false,
        },
        path: ID_PATH,
        query: &[revision::QUERY, dry_run::QUERY],
        headers: &[revision::HEADER],
        body: Some(RequestBody {
            schema: schema::<PatchBody>,
            example: include_str!("../../../examples/update_endpoint-request.json"),
        }),
        answers: &[Answer {
            status: 200,
            description: "The connection as it will be once applied, or, for a dry run, what the review would then show.",
            content: Content::Json {
                schema: schema::<PatchResult>,
                example: include_str!("../../../examples/update_endpoint.json"),
            },
        }],
    },
};
