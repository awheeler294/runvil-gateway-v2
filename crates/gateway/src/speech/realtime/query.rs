//! The live connection's query check (S-23.1), ported from Vinnie's
//! `stt/api/src/realtime/query.rs` (R-95): the query must be exactly
//! `intent=transcription`. A missing, repeated, malformed or extra
//! parameter, or another intent, is refused; all get the same bare 400, so
//! the old code's separate reasons are left out. Nothing is decoded:
//! `%74ranscription` is another intent.

/// Whether the upgrade request's `query` is exactly `intent=transcription`.
pub(in crate::speech) fn accepted(query: Option<&str>) -> bool {
    let Some(query) = query.filter(|query| !query.is_empty()) else {
        return false;
    };
    let mut intent = None;
    for parameter in query.split('&') {
        let mut parts = parameter.split('=');
        let name = parts.next().unwrap_or_default();
        let Some(value) = parts.next() else {
            return false;
        };
        if name != "intent" || value.is_empty() || parts.next().is_some() {
            return false;
        }
        if intent.replace(value).is_some() {
            return false;
        }
    }
    intent == Some("transcription")
}
