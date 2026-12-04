// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { ConfigLogEntry, DryRunAnswer, Entry } from "./api.ts";
import type { Operation, Queue, RecommendedSampling, Reset, SecretStatus, ShownLayers, Source } from "./api-3.ts";
import type { Source2, Status, Status2 } from "./api-4.ts";

/** One row in full (S-21.22). */
export interface Full {
  id: string;
  route: string;
  method: string;
  model: string | null;
  with_key: boolean;
  kind: string;
  status: Status2;
  started_at: number;
  updated_at: number;
  finished_at: number | null;
  duration_ms: number;
  prompt_preview: string;
  reply_preview: string;
  prompt_truncated: boolean;
  reply_truncated: boolean;
  prompt_tokens: number | null;
  completion_tokens: number | null;
  total_tokens: number | null;
  tokens_per_second: number | null;
  prompt_tokens_per_second: number | null;
  decode_ms: number | null;
  first_token_ms: number | null;
  stop_reason: string | null;
  error: string | null;
  reply: string;
  prompt: string | null;
}

/** `GET /health`'s body (C-2.1, S-4.15). */
export interface Health {
  status: string;
  models: HealthModel[];
  hf_relay: string | null;
  version?: string | null;
}

/** One model of `/health` (S-4.15). */
export interface HealthModel {
  id: string;
  state: string;
}

/** `GET /admin/hf/token`'s answer (S-17.8). */
export interface HfToken {
  revision: string;
  status: SecretStatus;
  hint: string | null;
  source: Source | null;
  stored: SecretStatus;
}

/** `POST /admin/hf/token/validate`'s answer (S-17.9). */
export interface HfTokenCheck {
  status: HfTokenCheckStatus;
  retry_after_seconds: number | null;
}

/** What the check says (S-17.9). */
export type HfTokenCheckStatus = "missing" | "valid" | "invalid" | "rate_limited" | "unavailable";

/** `PUT /admin/hf/token`'s body (S-17.8), for the OpenAPI document only: the route reads the body itself. */
export interface HfTokenRequest {
  token: string;
}

/** A write's answers, for the OpenAPI document only. */
export type HfTokenResult = HfTokenStaged | DryRunAnswer;

/** A write's answer (S-2.7): the staged files and the revision after it. */
export interface HfTokenStaged {
  staged: string[];
  revision: string;
}

/** The proof. */
export interface IdentityProof {
  proof: string;
  pid: number;
  version: string;
}

/** What `POST /admin/identity` takes. */
export interface IdentityRequest {
  challenge: string;
}

/** The job's state. */
export type JobState = "idle" | "running" | "success" | "error";

/** `gpu_layers` on the load route, for the OpenAPI document only. */
export type Layers = number | string;

/** `GET /admin/library`'s body. */
export interface LibraryList {
  models: LibraryModel[];
}

/** One row of `GET /admin/library` (S-9.7), in its order. */
export interface LibraryModel {
  name: string;
  title: string;
  author: string;
  quant: string;
  repo: string | null;
  downloaded: boolean;
  size_bytes: number;
  location: string | null;
  removable: boolean;
  files: string[] | null;
  added_by: string;
  state: string;
  error: string | null;
  loaded: boolean;
  reload_required: boolean;
  memory_warning: string | null;
}

/** `GET /admin/logs/sources`'s answer (S-21.5). */
export interface Listed {
  sources: Source2[];
  default_source_id: string | null;
  log_dir: string;
}

/** `GET /admin/requests`'s answer (S-21.21). */
export interface Listed2 {
  status: string;
  server_time: number;
  active_model: string | null;
  context_length: number | null;
  active_requests: number;
  queue: Queue | null;
  enabled: boolean;
  entries: Entry[];
}

/** One backend and the latest release's build of it for this computer. */
export interface LlamaBuildOption {
  backend: string;
  available: boolean;
  unavailable_reason: string | null;
  release_tag: string;
  asset: string | null;
  download_size_bytes: number | null;
}

/** `GET /admin/llama/backend`'s answer (S-13.31). */
export interface LlamaBuilds {
  supported: boolean;
  reason: string | null;
  source: string;
  backend: string | null;
  automatic: string;
  installed_tag: string | null;
  backend_choice: string;
  backend_choice_applied: boolean;
  options: LlamaBuildOption[];
  error: string | null;
  job: LlamaJob;
}

/** `POST /admin/llama/install`'s body (S-13.42), for the OpenAPI document only: [`parse`] reads the body itself, so its refusals keep the spec's words. The body may be empty. */
export interface LlamaInstallRequest {
  backend?: string | null;
  confirm_large?: boolean | null;
  replace?: boolean | null;
}

/** `POST /admin/llama/install`'s answer (S-13.42). */
export interface LlamaInstallStarted {
  started: boolean;
  job: LlamaJob;
}

/** The job as the routes show it (S-13.26). */
export interface LlamaJob {
  state: JobState;
  operation: Operation | null;
  requested_backend: string | null;
  message: string | null;
  from_tag: string | null;
  to_tag: string | null;
  reload_required: boolean | null;
  error: string | null;
  progress: number | null;
  phase: string | null;
  started_at: string | null;
  finished_at: string | null;
}

/** The answer of `GET /admin/llama/options` (S-11.14). */
export interface LlamaOptions {
  flags: Record<string, string>;
  managed: string[];
  switch_flags: string[];
  max_bytes: number;
  windows_command_budget: number;
  default_parallel_slots: number;
  parallel_slots_clamped: boolean;
  probe_ok: boolean;
}

/** One change (S-13.29). */
export interface LlamaReleaseChange {
  summary: string;
  links: LlamaReleaseNoteLink[];
}

/** One link in a change (S-13.30): only to `https://github.com/`. */
export interface LlamaReleaseNoteLink {
  label: string;
  url: string;
}

/** `GET /admin/llama/release-notes`'s answer (S-13.28). */
export interface LlamaReleaseNotes {
  matched: boolean;
  installed_tag: string | null;
  latest_tag: string | null;
  changes: LlamaReleaseChange[];
  total_changes: number;
  truncated: boolean;
  release_url: string | null;
  error: string | null;
}

/** `POST /admin/llama/backend`'s answer (S-13.32). */
export interface LlamaSwitch {
  started: boolean;
  reason: string | null;
  message: string | null;
  job: LlamaJob;
}

/** `POST /admin/llama/backend`'s body (S-13.32), for the OpenAPI document only: [`parse`] reads the body itself, so its refusals keep the spec's words. Other keys are ignored. */
export interface LlamaSwitchRequest {
  backend: string;
  confirm_large?: boolean | null;
}

/** `GET /admin/llama/update`'s answer (S-13.24). */
export interface LlamaUpdate {
  supported: boolean;
  reason: string | null;
  source: string;
  release_repo: string;
  installed_tag: string | null;
  installed_at: string | null;
  backend: string | null;
  latest_tag: string | null;
  update_available: boolean;
  stale: boolean;
  age_days: number | null;
  update_size_bytes: number | null;
  error: string | null;
  job: LlamaJob;
}

/** `POST /admin/llama/update`'s body (S-13.25), for the OpenAPI document only: [`parse`] reads the body itself, so its refusals keep the spec's words. The body may be empty. */
export interface LlamaUpdateRequest {
  backend?: string | null;
  confirm_large?: boolean | null;
  force?: boolean | null;
}

/** `POST /admin/llama/update`'s answer (S-13.25). */
export interface LlamaUpdateStarted {
  started: boolean;
  job: LlamaJob;
}

/** `GET /admin/load-progress`'s answer (S-10.22). */
export interface LoadProgress {
  model: string;
  phase: string;
  bytes_loaded: number;
  bytes_total: number;
  fraction: number | null;
  error: string | null;
}

/** The model to load (S-10.5), and its load settings for this load. */
export interface LoadRequest {
  model: string;
  allow_partial_fit?: boolean;
  cache_ram?: number | null;
  cache_type_k?: string | null;
  cache_type_v?: string | null;
  chat_template?: string | null;
  ctx_checkpoints?: number | null;
  gpu_layers?: Layers | null;
  keep_loaded?: boolean;
  memory_mapping?: string | null;
  n_batch?: number | null;
  n_ubatch?: number | null;
  reload?: boolean;
}

/** What a model would load with now (S-9.17). */
export interface LoadSettings {
  context: number | null;
  gpu_layers: ShownLayers;
  parallel: number | null;
  extra_args: string[];
  gpus: number[] | null;
  tensor_split: number[] | null;
}

/** `POST /admin/load-model`'s answer (S-10.5). */
export interface LoadedModel {
  status: string;
  model: string;
  evicted: string[];
  context: number | null;
  max_context: number | null;
  memory_warning: string | null;
  cpu_fallback: string | null;
}

/** One entry (E-1.8). */
export interface LocalModel {
  revision: string;
  local_model: LocalModelEntry;
  running: Record<string, unknown> | null;
}

/** One entry as the settings show it (`env` values as `"***"`, references as written), with how it differs from what runs. */
export interface LocalModelEntry {
  pending: LocalModelPending | null;
}

/** One local model's entry (S-10.25). */
export interface LocalModelEntry2 {
  name: string;
  state: string;
  error: string | null;
  loaded: boolean;
  pid: number | null;
  in_progress: number;
  idle_seconds: number;
  restarts: number;
  bytes_loaded: number;
  bytes_total: number;
  slots: number | null;
  running: number | null;
  waiting: number | null;
  reload_required: boolean;
  recommended_sampling: RecommendedSampling | null;
  context: number | null;
  max_context: number | null;
  memory_warning: string | null;
  cpu_fallback: string | null;
}

/** How an entry differs from what runs (E-1.6). */
export type LocalModelPending = "added" | "changed" | "removed";

/** A removal's answers, for the OpenAPI document only. */
export type LocalModelRemoveResult = LocalModelRemovedStaged | DryRunAnswer;

/** What removing an entry removed with it (E-1.8). */
export interface LocalModelRemoved {
  local_model: string;
  profiles: string[];
  aliases: string[];
}

/** A removal's answer (E-1.8). */
export interface LocalModelRemovedStaged {
  staged: string[];
  revision: string;
  removed: LocalModelRemoved;
}

/** A write's answer (E-1.6). */
export interface LocalModelStaged {
  staged: string[];
  revision: string;
  local_model: LocalModelEntry;
}

/** A [[local_model]] entry's keys, as get_config's config has them (name, source, load settings, sampling defaults, companions). */
export type LocalModelValues = Record<string, unknown>;

/** A write's answers, for the OpenAPI document only. */
export type LocalModelWriteResult = LocalModelStaged | DryRunAnswer;

/** The list (E-1.8). */
export interface LocalModels {
  revision: string;
  local_models: LocalModelEntry[];
}

/** A read's answers. */
export type LocalModelsRead = LocalModels | LocalModel;

/** `GET /admin/config-log`'s answer (E-1.19). */
export interface LogAnswer {
  entries: ConfigLogEntry[];
}

/** `GET /admin/logs`'s answer (S-21.6). */
export interface LogRead {
  status: Status;
  reason: string | null;
  source_id: string | null;
  path: string | null;
  lines: string[];
  cursor: string | null;
  reset: boolean;
  reset_reason: Reset | null;
  dropped_bytes: number;
  truncated_head: boolean;
  more_pending: boolean;
  size_bytes: number;
}

/** `GET /admin/model-chat-template`'s answer (S-9.19). */
export interface ModelChatTemplate {
  model: string;
  chat_template: string | null;
}

/** `GET /admin/model-info`'s answer: a local model's details (S-9.17), or what Hugging Face says about a repo not on the computer (S-9.18). */
export interface ModelInfo {
  model: string;
  name: string | null;
  vision: boolean;
  embedding: boolean;
  gguf: boolean;
  quant: string | null;
  native_context: number | null;
  size_bytes: number | null;
  downloaded: boolean;
  loaded: boolean;
  load_settings: LoadSettings | null;
}
