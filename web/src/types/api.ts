// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// The Gateway's answers and request bodies (E-2.1), as TypeScript types;
// each operation's answer and body are in operations.ts, exported from here too.

import type { LocalModelRemovedStaged, ModelListEntry, NamedEntry, OnlineModelListEntry, Operation, SecretStatus, SettingEntry, Source, StagedChange, StagedVia, Variable } from "./api-2.ts";

/** One alias (E-1.11). */
export interface Alias {
  revision: string;
  alias: NamedEntry;
  running: Record<string, unknown> | null;
}

/** A removal's answers, for the OpenAPI document only. */
export type AliasRemoveResult = AliasRemovedStaged | DryRunAnswer;

/** What a removal removed (E-1.6). */
export interface AliasRemoved {
  alias: string;
}

/** A removal's answer (E-1.6). */
export interface AliasRemovedStaged {
  staged: string[];
  revision: string;
  removed: AliasRemoved;
}

/** A write's answer (E-1.6). */
export interface AliasStaged {
  staged: string[];
  revision: string;
  alias: NamedEntry;
}

/** An [[alias]] entry's keys: name (1 to 64 letters, digits, '.', '_' or '-') and model, the model it stands for. */
export type AliasValues = Record<string, unknown>;

/** A write's answers, for the OpenAPI document only. */
export type AliasWriteResult = AliasStaged | DryRunAnswer;

/** The list (E-1.11). */
export interface Aliases {
  revision: string;
  aliases: NamedEntry[];
}

/** One entry of the list: a local model's or an online model's. */
export type AnyModelListEntry = ModelListEntry | OnlineModelListEntry;

/** When a change takes effect (S-2.6). */
export type Applies = "apply" | "next_request" | "next_load" | "next_download" | "next_start";

/** `POST /admin/config-apply`'s answer (S-2.9). */
export interface ApplyAnswer {
  applied: boolean;
  reloaded: boolean;
  restart_required: boolean;
  revision: string;
}

/** `DELETE /admin/downloads/{id}`'s body (S-18.17). */
export interface CancelledDownload {
  cancelled: boolean;
  id: number;
}

/** One graphics card (S-12.9). */
export interface Card {
  index: number;
  device: string;
  vendor: string;
  backend: string;
  name: string;
  total_bytes: number;
  free_bytes: number;
  integrated: boolean | null;
}

/** `GET /admin/config`'s body (S-2.6). */
export interface ConfigAnswer {
  config: Record<string, unknown>;
  settings: Record<string, SettingEntry>;
  revision: string;
}

/** `GET /admin/config-dirty`'s answer (S-2.8). */
export interface ConfigDirty {
  dirty: boolean;
  files: string[];
  sections: string[];
  revision: string;
}

/** What an entry records (E-1.19's `action`). */
export type ConfigLogAction = "stage" | "revert" | "apply" | "file_changed";

/** Who made a change (E-1.19's `by`). */
export interface ConfigLogBy {
  kind: ConfigLogByKind;
  name: string | null;
  via: StagedVia | null;
}

/** Who made a change, by kind. */
export type ConfigLogByKind = "page" | "gateway_key" | "file";

/** One entry of the change log (E-1.19), for the OpenAPI document only: the route answers the entries as the file holds them. */
export interface ConfigLogEntry {
  at: string;
  action: ConfigLogAction;
  by: ConfigLogBy;
  revision: string;
  changes: StagedChange[];
}

/** The processor: `{"logical_cores", "physical_cores"}`, each null when the system does not say. */
export interface Cpu {
  logical_cores: number | null;
  physical_cores: number | null;
}

/** The drive reading: all four fields, or all null when a folder on the way cannot be read or no drive holds it. */
export interface Disk {
  path: string | null;
  total_gb: number | null;
  free_gb: number | null;
  percent_used: number | null;
}

/** One row of `GET /admin/downloads` (S-18.16), in its order. */
export interface Download {
  id: number | null;
  source: string;
  status: string;
  error: string | null;
  bytes_done: number;
  bytes_total: number;
  fraction: number | null;
  bytes_per_second: number;
  eta_seconds: number | null;
  model: string | null;
  started_by: string;
}

/** `GET /admin/downloads`'s body (S-18.16). */
export interface DownloadList {
  downloads: Download[];
}

/** A download to start (S-18.15). */
export interface DownloadRequest {
  source: string;
  mmproj?: boolean | null;
  target_dir?: string | null;
}

/** The answer to a dry run (E-1.4). */
export interface DryRunAnswer {
  dry_run: boolean;
  revision: string;
  changes: StagedChange[];
  restart_required: boolean;
  kept_from_disk?: string[];
  secrets_missing?: string[];
}

/** How an entry differs from what runs (E-1.6). */
export type EntryPending = "added" | "changed" | "removed";

/** `GET /admin/env`'s body (S-2.3). */
export interface EnvAnswer {
  variables: Variable[];
}

/** The envelope's inner object, in the contract's order. */
export interface ErrorDetail {
  message: string;
  type: ErrorType;
  code: string;
  errors?: ErrorProblem[] | null;
  param?: string | null;
  revision?: string | null;
}

/** The error envelope every refusal and failure is answered with (C-11.1). */
export interface ErrorEnvelope {
  error: ErrorDetail;
}

/** One problem of an admin route's refusal (E-1.5). */
export interface ErrorProblem {
  pointer: string;
  message: string;
  hint: string | null;
}

/** The error types of the envelope (C-11.1). */
export type ErrorType = "authentication_error" | "invalid_request_error" | "rate_limit_error" | "server_error";

/** `GET /health`'s body (C-2.1). */
export interface Health {
  status: string;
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

/** The job's state. */
export type JobState = "idle" | "running" | "success" | "error";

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

export * from "./api-2.ts";
export * from "./operations.ts";
