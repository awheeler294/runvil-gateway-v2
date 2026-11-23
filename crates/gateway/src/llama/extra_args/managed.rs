//! The options the Gateway manages, which a checked `extra_args` list may
//! not hold (S-11.15, step 2), in the spec's order.

/// The options the Gateway manages (S-11.15).
pub(crate) const MANAGED: &[&str] = &[
    // The model and slots.
    "-np",
    "--parallel",
    "--n-parallel",
    "-m",
    "--model",
    "-a",
    "--alias",
    "-mu",
    "--model-url",
    "-dr",
    "--docker-repo",
    "-hf",
    "-hfr",
    "--hf-repo",
    "-hff",
    "--hf-file",
    "-hfv",
    "-hfrv",
    "--hf-repo-v",
    "-hffv",
    "--hf-file-v",
    "-hft",
    "--hf-token",
    "-mmu",
    "--mmproj-url",
    // Network and keys.
    "--host",
    "--port",
    "--path",
    "--api-prefix",
    "--reuse-port",
    "--api-key",
    "--api-key-file",
    "--ssl-key-file",
    "--ssl-cert-file",
    // The model server's own web page.
    "--webui",
    "--no-webui",
    "--ui",
    "--no-ui",
    "--ui-config",
    "--webui-config",
    "--ui-config-file",
    "--webui-config-file",
    "--ui-mcp-proxy",
    "--webui-mcp-proxy",
    "--no-ui-mcp-proxy",
    "--no-webui-mcp-proxy",
    // Router mode.
    "--models-dir",
    "--models-preset",
    "--models-max",
    "--models-autoload",
    "--no-models-autoload",
    // Model type and tools.
    "--embedding",
    "--embeddings",
    "--rerank",
    "--reranking",
    "--pooling",
    "--tools",
    "-ag",
    "--agent",
    "-no-ag",
    "--no-agent",
    "--tools-runtime",
    "--mcp-servers-config",
    "--mcp-servers-json",
    // Cross-site access.
    "--cors-origins",
    "--cors-headers",
    "--cors-methods",
    "--cors-credentials",
    "--no-cors-credentials",
    // Files the model server writes.
    "--media-path",
    "--log-file",
    "--log-disable",
    "--slot-save-path",
    // Options that only print and exit.
    "-h",
    "--help",
    "--usage",
    "--version",
    "--list-devices",
    "-cl",
    "--cache-list",
    "--completion-bash",
];

/// The options whose refusal says to set `parallel` instead.
const SLOTS: [&str; 3] = ["-np", "--parallel", "--n-parallel"];

/// S-11.15's refusal of the option named `name`, when the Gateway manages
/// it.
pub(super) fn refusal(name: &str) -> Option<String> {
    if !MANAGED.contains(&name) {
        return None;
    }
    let hint = if SLOTS.contains(&name) {
        "; set parallel instead"
    } else {
        ""
    };
    Some(format!(
        "llama-server flag '{name}' is managed by the Gateway and cannot be passed as an extra arg{hint}"
    ))
}
