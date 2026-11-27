// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { AnyModelListEntry, ConfigLogEntry, DryRunAnswer, Entry, EntryPending, JobState } from "./api.ts";
import type { Queue, Reset, StagedChange, Status, Thinking } from "./api-3.ts";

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

/** The model to load (S-10.5). */
export interface LoadRequest {
  model: string;
  allow_partial_fit?: boolean;
  keep_loaded?: boolean;
  reload?: boolean;
}

/** What a model would load with now (S-9.17): the MVP's entries set only the context. */
export interface LoadSettings {
  context: number | null;
  gpu_layers: number | null;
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

/** The model list (C-5.1). */
export interface ModelList {
  object: string;
  data: AnyModelListEntry[];
}

/** One entry of the list, in S-9.2's order. */
export interface ModelListEntry {
  id: string;
  object: string;
  kind: string;
  description: string;
  context: number;
  thinking: Thinking;
  images: boolean;
  parallel_tool_calls: boolean;
  alias_for?: string | null;
  created?: number | null;
  default_temperature?: number;
  max_output?: number;
  native_context?: number | null;
  owned_by?: string | null;
  quant?: string | null;
}

/** `GET /admin/model-path`'s answer (S-19.30). */
export interface ModelPath {
  path: string;
  folder: boolean;
}

/** One row of the version list (S-17.17), in its order. */
export interface ModelVersion {
  file: string;
  quant: string;
  size_bytes: number;
  download_bytes: number;
  downloaded: boolean;
  partly_downloaded: boolean;
  remaining_bytes: number | null;
  unfinished_transport: string | null;
  resumable: boolean;
  has_update: boolean;
  missing_helper_file: string | null;
  missing_helper_bytes: number;
}

/** The version list (S-17.17). */
export interface ModelVersions {
  repo: string;
  versions: ModelVersion[];
  vision: boolean;
  default_version: string | null;
  from_disk: boolean;
}

/** One entry as the settings show it, with how it differs from what runs. */
export interface NamedEntry {
  pending: EntryPending | null;
}

/** One entry (E-1.9). */
export interface OnlineModel {
  revision: string;
  model: NamedEntry;
  running: Record<string, unknown> | null;
}

/** An online model's entry (S-9.3): its `[[model]]` entry's fields, with the capability fields it sets. */
export interface OnlineModelListEntry {
  id: string;
  object: string;
  kind: string;
  description: string;
  thinking: string;
  alias_for?: string | null;
  context?: number | null;
  created?: number | null;
  owned_by?: string | null;
}

/** A removal's answers, for the OpenAPI document only. */
export type OnlineModelRemoveResult = OnlineModelRemovedStaged | DryRunAnswer;

/** What a removal removed (E-1.9). */
export interface OnlineModelRemoved {
  model: string;
  aliases: string[];
}

/** A removal's answer (E-1.9). */
export interface OnlineModelRemovedStaged {
  staged: string[];
  revision: string;
  removed: OnlineModelRemoved;
}

/** A write's answer (E-1.6). */
export interface OnlineModelStaged {
  staged: string[];
  revision: string;
  model: NamedEntry;
}

/** A [[model]] entry's keys, as get_config's config has them: name, kind, description, context, thinking, upstream, endpoints and the capability fields. */
export type OnlineModelValues = Record<string, unknown>;

/** A write's answers, for the OpenAPI document only. */
export type OnlineModelWriteResult = OnlineModelStaged | DryRunAnswer;

/** The list (E-1.9). */
export interface OnlineModels {
  revision: string;
  models: NamedEntry[];
}

/** A read's answers. */
export type OnlineModelsRead = OnlineModels | OnlineModel;

/** What the job does. */
export type Operation = "install" | "update" | "switch";

/** `GET /admin/orphans`'s answer (S-19.27). */
export interface Orphans {
  orphans: Record<string, unknown>[];
  total_bytes: number;
}

/** `GET /admin/config-pending`'s answer (S-2.8). */
export interface PendingConfig {
  pending: boolean;
  config: Record<string, unknown> | null;
  changes: StagedChange[];
  restart_required: boolean;
  profile: PendingProfile;
  file_changed_since_staged: boolean;
  revision: string;
}

/** The saved profile selection (C-12.2). */
export interface PendingProfile {
  active_profile: string | null;
}

/** One profile (E-1.12). */
export interface Profile {
  revision: string;
  profile: NamedEntry;
  running: Record<string, unknown> | null;
}

/** A removal's answers, for the OpenAPI document only. */
export type ProfileRemoveResult = ProfileRemovedStaged | DryRunAnswer;

/** What a removal removed (E-1.6). */
export interface ProfileRemoved {
  profile: string;
}

/** A removal's answer (E-1.6). */
export interface ProfileRemovedStaged {
  staged: string[];
  revision: string;
  removed: ProfileRemoved;
}
