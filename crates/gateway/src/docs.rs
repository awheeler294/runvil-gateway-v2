//! Docs made from the code (ENHANCEMENTS.md section 2): the OpenAPI
//! document `GET /openapi.json` (E-2.1), built from the route registry's
//! descriptions (E-2.2) by [`openapi`]. A copy is kept in the repository
//! at `docs/openapi.json`, refreshed by `cargo xtask docs` (E-2.5).

pub(crate) mod config_schema;
pub(crate) mod openapi;
mod routes;

#[cfg(test)]
#[path = "docs-tests.rs"]
mod tests;
