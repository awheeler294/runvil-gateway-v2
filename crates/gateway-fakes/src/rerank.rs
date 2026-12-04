//! What the fakes answer a rerank request.

/// The results a rerank request gets: each document scored by the share of
/// the query's words it holds (case ignored), best first (equal scores in
/// the documents' order), cut to `top_n` when it is given.
pub(crate) fn rerank_results(body: &serde_json::Value) -> Vec<serde_json::Value> {
    let words = |text: &serde_json::Value| -> Vec<String> {
        let text = text.as_str().unwrap_or_default();
        text.split_whitespace().map(str::to_lowercase).collect()
    };
    let query = words(&body["query"]);
    let mut scored: Vec<(usize, f64)> = body["documents"]
        .as_array()
        .into_iter()
        .flatten()
        .enumerate()
        .map(|(index, document)| {
            let held = words(document);
            let shared = query.iter().filter(|word| held.contains(word)).count();
            let count = |number: usize| f64::from(u32::try_from(number).unwrap_or(u32::MAX));
            (index, count(shared) / count(query.len().max(1)))
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    if let Some(top) = body["top_n"].as_u64() {
        scored.truncate(usize::try_from(top).unwrap_or(usize::MAX));
    }
    scored
        .into_iter()
        .map(|(index, score)| serde_json::json!({"index": index, "relevance_score": score}))
        .collect()
}
