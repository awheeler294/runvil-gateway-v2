// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// The Gateway's answers and request bodies (E-2.1), as TypeScript types.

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

/** The envelope's inner object, in the contract's order. */
export interface ErrorDetail {
  message: string;
  type: ErrorType;
  code: string;
  param?: string | null;
}

/** The error envelope every refusal and failure is answered with (C-11.1). */
export interface ErrorEnvelope {
  error: ErrorDetail;
}

/** The error types of the envelope (C-11.1). */
export type ErrorType = "authentication_error" | "invalid_request_error" | "rate_limit_error" | "server_error";

/** `GET /health`'s body (C-2.1). */
export interface Health {
  status: string;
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

/** `GET /admin/model-info`'s answer for a local model (S-9.17). */
export interface ModelInfo {
  model: string;
  name: string;
  vision: boolean;
  embedding: boolean;
  gguf: boolean;
  quant: string | null;
  native_context: number | null;
  size_bytes: number | null;
  downloaded: boolean;
  loaded: boolean;
  load_settings: LoadSettings;
}

/** The model list (C-5.1). */
export interface ModelList {
  object: string;
  data: ModelListEntry[];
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
  created?: number | null;
  default_temperature?: number | null;
  max_output?: number | null;
  owned_by?: string | null;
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

/** What the job does. */
export type Operation = "install" | "update" | "switch";

/** `GET /admin/orphans`'s answer (S-19.27). */
export interface Orphans {
  orphans: Record<string, unknown>[];
  total_bytes: number;
}

/** `GET /admin/profiles`'s body (C-7.1). */
export interface Profiles {
  profiles: string[];
}

/** The summary: exactly the contract's two fields (C-7.4). */
export interface ProgressSummary {
  busy: boolean;
  text: string;
}

/** The computer's memory: total, and available ("free"). */
export interface Ram {
  total_bytes: number;
  free_bytes: number;
}

/** `POST /admin/library/remove-preview`'s answer (S-19.28). */
export interface RemovalPreview {
  repo: string;
  version: string | null;
  freed_bytes: number;
}

/** What to preview the removal of (S-19.28). */
export interface RemovePreviewRequest {
  repo: string;
  version?: string | null;
}

/** The model to remove (S-19.24). */
export interface RemoveRequest {
  model: string;
}

/** `POST /admin/library/remove`'s answer (S-19.24). */
export interface RemovedModel {
  removed: string;
  freed_bytes: number;
}

/** What to show in the file manager (S-19.31). */
export interface RevealRequest {
  model?: string | null;
  path?: string | null;
}

/** `POST /admin/reveal`'s answer (S-19.31). */
export interface Revealed {
  path: string;
}

/** `GET /admin/status`'s body: the contract's minimum (C-7.2) and `models` and `loading_models` (S-10.24). */
export interface StatusReport {
  profile: string | null;
  progress: ProgressSummary;
  models: string[];
  loading_models: string[];
}

/** `POST /admin/switch-profile`'s answer (C-7.3). */
export interface SwitchAnswer {
  profile: string | null;
  restart_required: boolean;
}

/** The profile to start with next time (C-7.3). */
export interface SwitchRequest {
  name?: string | null;
}

/** `GET /admin/system`'s body (S-12.10). */
export interface SystemReport {
  cpu: Cpu;
  ram: Ram | null;
  disk: Disk;
  gpu_backend: string;
  gpu_source: string;
  gpu_note: string | null;
  gpus: Card[];
  hub: string;
}

/** `thinking` in the model list (S-6.21, C-5.1). */
export type Thinking = "never" | "always" | "switchable";

/** The model to unload (S-10.8). */
export interface UnloadRequest {
  model: string;
  force?: boolean;
}

/** `POST /admin/unload-model`'s answer (S-10.8). */
export interface UnloadedModel {
  status: string;
  model: string;
  was_loaded: boolean;
}

// Each operation's answer when it works, and its request body.
export type ListCachesAnswer = { caches: ({ key: string; group: string; opt_in: boolean; paths: string[]; measured_paths: string[]; size_bytes: number; entry_count: number; system_disk_bytes: number | null; present: boolean; clearable: boolean; clear_size_bytes: number; clear_entry_count: number; blocked_reason: string | null; })[]; total_bytes: number; clearable_bytes: number; free_bytes: number | null; total_disk_bytes: number | null; refreshing: boolean; };
export type ClearCachesAnswer = { results: { key: string; freed_bytes: number; removed_entries: number; errors: string[]; }[]; freed_bytes: number; sizes: { caches: ({ key: string; group: string; opt_in: boolean; paths: string[]; measured_paths: string[]; size_bytes: number; entry_count: number; system_disk_bytes: number | null; present: boolean; clearable: boolean; clear_size_bytes: number; clear_entry_count: number; blocked_reason: string | null; })[]; total_bytes: number; clearable_bytes: number; free_bytes: number | null; total_disk_bytes: number | null; refreshing: boolean; }; };
export type ClearCachesBody = { keys: string[]; };
export type ListCacheEntriesAnswer = { entries: { name: string; path: string; size_bytes: number; }[]; truncated: boolean; };
export type ListDownloadsAnswer = DownloadList;
export type StartDownloadAnswer = Download;
export type StartDownloadBody = DownloadRequest;
export type CancelDownloadAnswer = CancelledDownload;
export type BrowseFoldersAnswer = { current: string; parent: string | null; entries: { name: string; has_models: boolean; hidden: boolean; }[]; suggestions: string[]; truncated: boolean; model_files_here: string[]; };
export type SuggestFoldersAnswer = { folders: string[]; };
export type GetHuggingFaceModelAnswer = Record<string, unknown>;
export type ListModelVersionsAnswer = ModelVersions;
export type SearchHuggingFaceAnswer = Record<string, unknown>[];
export type ListLibraryAnswer = LibraryList;
export type RemoveModelFilesAnswer = RemovedModel;
export type RemoveModelFilesBody = RemoveRequest;
export type PreviewModelRemovalAnswer = RemovalPreview;
export type PreviewModelRemovalBody = RemovePreviewRequest;
export type GetLlamaBackendAnswer = LlamaBuilds;
export type SwitchLlamaBackendAnswer = LlamaSwitch;
export type SwitchLlamaBackendBody = LlamaSwitchRequest;
export type InstallLlamaCppAnswer = LlamaInstallStarted;
export type InstallLlamaCppBody = LlamaInstallRequest;
export type GetLlamaReleaseNotesAnswer = LlamaReleaseNotes;
export type GetLlamaUpdateAnswer = LlamaUpdate;
export type UpdateLlamaCppAnswer = LlamaUpdateStarted;
export type UpdateLlamaCppBody = LlamaUpdateRequest;
export type LoadModelAnswer = LoadedModel;
export type LoadModelBody = LoadRequest;
export type GetLoadProgressAnswer = LoadProgress;
export type GetModelInfoAnswer = ModelInfo;
export type GetModelPathAnswer = ModelPath;
export type ListOrphansAnswer = Orphans;
export type ListProfilesAnswer = Profiles;
export type RevealModelAnswer = Revealed;
export type RevealModelBody = RevealRequest;
export type GetStatusAnswer = StatusReport;
export type SwitchProfileAnswer = SwitchAnswer;
export type SwitchProfileBody = SwitchRequest;
export type GetSystemReportAnswer = SystemReport;
export type UnloadModelAnswer = UnloadedModel;
export type UnloadModelBody = UnloadRequest;
export type CheckHealthAnswer = Health;
export type GetOpenapiDocumentAnswer = Record<string, unknown>;
export type CreateChatCompletionAnswer = Record<string, unknown>;
export type CreateChatCompletionBody = Record<string, unknown>;
export type ListModelsAnswer = ModelList;
