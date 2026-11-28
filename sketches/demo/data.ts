// The demo's made-up sample data (milestone 17.9): a pretend computer with
// a few models, two online providers, three profiles, a handful of
// requests and logs. Nothing here is real: the folders are under
// C:\Users\demo, every key is shown masked ("***" or "demo…1234"), and no
// name belongs to anyone.

/** A JSON value, loosely. */
export type Json = Record<string, unknown>;

/** The folder every made-up path lives under. */
export const HOME = "C:\\Users\\demo";

/** The made-up Gateway key, only ever shown masked. */
export const DEMO_KEY_HINT = "demo…1234";

/** A model in the library (`GET /admin/library`). */
export interface DemoModel {
  name: string;
  title: string;
  author: string;
  quant: string;
  repo: string | null;
  size_bytes: number;
  location: string;
  removable: boolean;
  files: string[];
  added_by: string;
  loaded: boolean;
}

/** The models on the pretend computer. */
export function sampleLibrary(): DemoModel[] {
  return [
    {
      name: "Qwen/Qwen3-8B-GGUF:Q4_K_M",
      title: "Qwen3-8B-GGUF",
      author: "Qwen",
      quant: "Q4_K_M",
      repo: "Qwen/Qwen3-8B-GGUF:Q4_K_M",
      size_bytes: 5_027_783_488,
      location: "gateway",
      removable: true,
      files: ["Qwen3-8B-Q4_K_M.gguf"],
      added_by: "download",
      loaded: true,
    },
    {
      name: "Qwen/Qwen3-4B-GGUF:Q4_K_M",
      title: "Qwen3-4B-GGUF",
      author: "Qwen",
      quant: "Q4_K_M",
      repo: "Qwen/Qwen3-4B-GGUF:Q4_K_M",
      size_bytes: 2_497_281_024,
      location: "gateway",
      removable: true,
      files: ["Qwen3-4B-Q4_K_M.gguf"],
      added_by: "download",
      loaded: false,
    },
    {
      name: "ggml-org/gemma-3-1b-it-GGUF:Q4_K_M",
      title: "gemma-3-1b-it-GGUF",
      author: "ggml-org",
      quant: "Q4_K_M",
      repo: null,
      size_bytes: 806_058_240,
      location: "hf_cache",
      removable: false,
      files: ["gemma-3-1b-it-Q4_K_M.gguf"],
      added_by: "hf_cache",
      loaded: false,
    },
    {
      name: `${HOME}\\Models\\demo-finetune-Q4_K_M.gguf`,
      title: "demo-finetune-Q4_K_M",
      author: "local file",
      quant: "GGUF",
      repo: null,
      size_bytes: 2_310_000_000,
      location: "path",
      removable: false,
      files: [`${HOME}\\Models\\demo-finetune-Q4_K_M.gguf`],
      added_by: "scan_dir",
      loaded: false,
    },
  ];
}

/** The Secrets screen's made-up answers (milestone 18.9): only hints, never a key. */
export const SAMPLE_SECRETS = {
  /** `GET /admin/hf/token` (S-17.8): the token comes from the variable gateway.toml names. */
  hfToken: { status: "set", hint: "hf_…demo", source: "settings", stored: "missing" },
  /** The web search key's entry in `GET /admin/config`'s `settings` (S-2.12). */
  webSearchKey: { status: "missing", hint: null },
  /** `GET /admin/env` (S-2.3): the `.env` file's variables. */
  env: {
    variables: [
      { name: "HF_TOKEN_FOR_RUNVIL", set: true, hint: "hf_…demo", used_by: ["hf.token"] },
      { name: "OLD_DEMO_TOKEN", set: false, hint: null, used_by: [] },
    ],
  },
} as const;

/** The Security screen's made-up named keys (milestone 18.10): hints only. */
export function sampleNamedKeys(): Json[] {
  return [
    { id: "demo0000000000a1", name: "Harness on the laptop", hint: "rvg…demo", scope: "stage", created_at: "2026-11-20T09:14:00Z", expires_at: "2027-02-18T00:00:00Z", expired: false, last_used_at: "2026-11-27T21:02:00Z" },
    { id: "demo0000000000b2", name: "Home dashboard", hint: "rvg…dem2", scope: "read", created_at: "2026-10-02T18:40:00Z", expires_at: "2026-11-01T00:00:00Z", expired: true, last_used_at: "2026-10-31T23:58:00Z" },
  ];
}

/** A new named key in the demo: plainly not a real one. */
export const DEMO_NEW_KEY = "rvgw-demo-NOT-A-REAL-KEY";

/** The settings file in effect, in TOML's shape (`GET /admin/config`'s `config`). */
export function sampleConfig(): Json {
  return {
    "config-version": 0,
    server: { api_key: "***", trust_loopback: true, cors_origins: ["https://notes.example.com"], public_tunnel: false },
    local: { max_loaded_models: 2, scan_dirs: [`${HOME}\\Models`] },
    hf: { token: "${HF_TOKEN_FOR_RUNVIL}" },
    tools: { web_search: {} },
    endpoint: [
      { id: "openai", protocol: "openai", base_url: "https://api.openai.com/v1", api_key: "***" },
      { id: "mistral", protocol: "openai", base_url: "https://api.mistral.ai/v1", api_key: "***" },
      { id: "anthropic", protocol: "anthropic", base_url: "https://api.anthropic.com/v1", api_key: "***" },
      { id: "gemini", protocol: "openai", base_url: "https://generativelanguage.googleapis.com/v1beta/openai", api_key: "***" },
      { id: "groq", protocol: "openai", base_url: "https://api.groq.com/openai/v1", api_key: "***" },
      { id: "deepseek", protocol: "openai", base_url: "https://api.deepseek.com/v1", api_key: "***" },
      { id: "openrouter", protocol: "openai", base_url: "https://openrouter.ai/api/v1", api_key: "***" },
    ],
    model: [
      { name: "openai/gpt-4o-mini", upstream: "gpt-4o-mini", kind: "chat", context: 128000, images: true, endpoints: ["openai"] },
      { name: "openai/gpt-4.1", upstream: "gpt-4.1", kind: "chat", context: 1047576, images: true, endpoints: ["openai"] },
      { name: "openai/gpt-image-1", upstream: "gpt-image-1", kind: "image", endpoints: ["openai"] },
      { name: "openai/whisper-1", upstream: "whisper-1", kind: "transcription", endpoints: ["openai"] },
      { name: "openai/tts-1", upstream: "tts-1", kind: "speech", endpoints: ["openai"] },
      { name: "openai/text-embedding-3-small", upstream: "text-embedding-3-small", kind: "embedding", context: 8191, endpoints: ["openai"] },
      { name: "mistral/mistral-small-latest", upstream: "mistral-small-latest", kind: "chat", context: 32000, endpoints: ["mistral"] },
      { name: "mistral/mistral-embed", upstream: "mistral-embed", kind: "embedding", context: 8192, endpoints: ["mistral"] },
      { name: "anthropic/claude-3-5-haiku-latest", upstream: "claude-3-5-haiku-latest", kind: "chat", context: 200000, images: true, endpoints: ["anthropic"] },
      { name: "anthropic/claude-3-7-sonnet-latest", upstream: "claude-3-7-sonnet-latest", kind: "chat", context: 200000, images: true, endpoints: ["anthropic"] },
      { name: "gemini/gemini-2.0-flash", upstream: "gemini-2.0-flash", kind: "chat", context: 1048576, images: true, endpoints: ["gemini"] },
      { name: "groq/llama-3.3-70b-versatile", upstream: "llama-3.3-70b-versatile", kind: "chat", context: 131072, endpoints: ["groq"] },
      { name: "groq/whisper-large-v3", upstream: "whisper-large-v3", kind: "transcription", endpoints: ["groq"] },
      { name: "deepseek/deepseek-chat", upstream: "deepseek-chat", kind: "chat", context: 64000, endpoints: ["deepseek"] },
      { name: "openrouter/meta-llama/llama-3.1-8b-instruct", upstream: "meta-llama/llama-3.1-8b-instruct", kind: "chat", context: 131072, endpoints: ["openrouter"] },
    ],
    local_model: [
      { name: "qwen8", source: "Qwen/Qwen3-8B-GGUF:Q4_K_M" },
      { name: "qwen4", source: "Qwen/Qwen3-4B-GGUF:Q4_K_M" },
      { name: "gemma", source: "ggml-org/gemma-3-1b-it-GGUF:Q4_K_M" },
    ],
    profile: [
      { name: "default", models: ["qwen8", "qwen4"] },
      { name: "coding", models: ["qwen8"] },
      { name: "light", models: ["gemma"] },
    ],
  };
}

/** Seconds since 1970, as the Gateway's times are. */
export function nowSeconds(): number {
  return Date.now() / 1000;
}

/** One finished request in the monitor (`GET /admin/requests`). */
export function requestEntry(id: number, model: string, prompt: string, reply: string, agoSeconds: number, route = "/v1/chat/completions"): Json {
  const started = nowSeconds() - agoSeconds;
  const completion = Math.max(1, Math.round(reply.length / 4));
  const promptTokens = Math.max(1, Math.round(prompt.length / 4));
  return {
    id: `mon-demo${id.toString().padStart(28, "0")}`,
    route,
    method: "POST",
    model,
    with_key: true,
    kind: "request",
    status: "completed",
    started_at: started,
    updated_at: started + 1.8,
    finished_at: started + 1.8,
    duration_ms: 1800,
    prompt_preview: prompt,
    reply_preview: reply,
    prompt_truncated: false,
    reply_truncated: false,
    prompt_tokens: promptTokens,
    completion_tokens: completion,
    total_tokens: promptTokens + completion,
    tokens_per_second: 41.5,
    prompt_tokens_per_second: 910.2,
    decode_ms: 72.3,
    first_token_ms: 180,
    stop_reason: "stop",
    error: null,
    prompt: `user: ${prompt}`,
    reply,
  };
}

/** The requests already in the monitor when the demo opens. */
export function sampleRequests(): Json[] {
  return [
    requestEntry(4, "qwen8", "Summarise this meeting note in three bullet points.", "- Budget approved\n- Launch moved to May\n- Next review in two weeks", 40),
    requestEntry(3, "openai/gpt-4o-mini", "Translate 'good morning' into French.", "Bonjour.", 300),
    requestEntry(2, "qwen8", "Write a haiku about a quiet server room.", "Fans hum in the dark\nsmall lights blink their patient code\nthe night shift is calm", 900),
    requestEntry(1, "qwen4", "What is the capital of France?", "Paris.", 1800),
  ];
}

/** The log files (`GET /admin/logs/sources`). */
export function sampleLogSources(): Json {
  const logs = `${HOME}\\.runvil\\logs`;
  const now = Math.round(nowSeconds());
  return {
    sources: [
      {
        id: "llama-server:demo0000000000a1",
        family: "llama-server",
        label: "llama-Qwen_Qwen3-8B-GGUF_Q4_K_M-58001.log",
        path: `${logs}\\llama-Qwen_Qwen3-8B-GGUF_Q4_K_M-58001.log`,
        size_bytes: 48211,
        modified_at: now - 30,
        is_current: true,
      },
      { id: "gateway:demo0000000000b2", family: "gateway", label: "gateway.log", path: `${logs}\\gateway.log`, size_bytes: 12034, modified_at: now - 5, is_current: true },
    ],
    default_source_id: "llama-server:demo0000000000a1",
    log_dir: logs,
  };
}

/** Each log file's lines. */
export const LOG_LINES: Readonly<Record<string, readonly string[]>> = {
  "llama-server:demo0000000000a1": [
    `# ${HOME}\\.runvil\\llama\\llama-server.exe -m Qwen3-8B-Q4_K_M.gguf --port 58001`,
    "load_tensors: offloaded 37/37 layers to GPU",
    "llama_context: n_ctx = 32768",
    "main: model loaded",
    "srv  update_slots: all slots are idle",
    "prompt eval time =     26.37 ms /    24 tokens (  910.20 tokens per second)",
    "       eval time =     72.29 ms /     3 tokens (   41.50 tokens per second)",
  ],
  "gateway:demo0000000000b2": [
    "INFO runvil_gateway: listening on 127.0.0.1:8787",
    "INFO runvil_gateway: profile \"default\" started with qwen8, qwen4",
    "INFO runvil_gateway::local: loaded qwen8 in 4.2 s",
    "INFO runvil_gateway::requests: POST /v1/chat/completions qwen8 200 in 1.8 s (41.5 tokens/s)",
  ],
};
