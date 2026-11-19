//! llama-server's own routes, which the Gateway refuses on purpose
//! (S-4.16): the llama.cpp area signs them up as refused paths.

use linkme::distributed_slice;

use crate::http::registry::REFUSED_PATHS;

/// llama-server's own routes, written as S-4.16 compares them (no `/` at
/// either end, lower case); `slots/{*rest}` is every path under `slots/`.
#[distributed_slice(REFUSED_PATHS)]
#[expect(
    unsafe_code,
    reason = "linkme puts the paths in the linker section the registry reads"
)]
static LLAMA_SERVER_PATHS: &[&str] = &[
    "apply-template",
    "audio/transcriptions",
    "chat/completions",
    "chat/completions/input_tokens",
    "completion",
    "completions",
    "cors-proxy",
    "detokenize",
    "embedding",
    "embeddings",
    "health",
    "infill",
    "lora-adapters",
    "metrics",
    "models",
    "models/load",
    "models/sse",
    "models/unload",
    "props",
    "rerank",
    "reranking",
    "responses",
    "responses/input_tokens",
    "slots",
    "slots/{*rest}",
    "tokenize",
    "tools",
    "v1/chat/completions/control",
    "v1/chat/completions/input_tokens",
    "v1/health",
    "v1/rerank",
    "v1/reranking",
    "v1/responses/input_tokens",
    "v1/stream",
    "v1/streams/lookup",
];
