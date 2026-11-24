// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { AnyModelListEntry, Applies, Card, ConfigLogEntry, Cpu, Disk, DryRunAnswer, EntryPending } from "./api.ts";
import type { Thinking } from "./api-3.ts";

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
  created?: number | null;
  default_temperature?: number;
  max_output?: number;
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

/** One entry as the settings show it, with how it differs from what runs. */
export interface NamedEntry {
  pending: EntryPending | null;
}

/** An online model's entry (S-9.3): its `[[model]]` entry's fields, with the capability fields it sets. */
export interface OnlineModelListEntry {
  id: string;
  object: string;
  kind: string;
  description: string;
  thinking: string;
  context?: number | null;
  created?: number | null;
  owned_by?: string | null;
}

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

/** A write's answer (E-1.6). */
export interface ProfileStaged {
  staged: string[];
  revision: string;
  profile: NamedEntry;
}

/** A [[profile]] entry's keys: name and models, the [[local_model]] and [[stt_model]] entries it loads at start-up, in order. */
export type ProfileValues = Record<string, unknown>;

/** A write's answers, for the OpenAPI document only. */
export type ProfileWriteResult = ProfileStaged | DryRunAnswer;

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

/** `POST /admin/config-revert`'s answer (S-2.10). */
export interface RevertAnswer {
  reverted: string[];
  revision: string;
}

/** A secret's state (S-2.12). */
export type SecretStatus = "set" | "missing" | "reenter";

/** One setting of a section (E-1.7): its entry as `GET /admin/config` gives it, and its staged value when a staged edit changes it. */
export interface SectionSetting {
  default: string | number | boolean | null | unknown[] | Record<string, unknown>;
  source: Source;
  applies: Applies;
  changeable: boolean;
  exists?: boolean;
  free_bytes?: number | null;
  hint?: string | null;
  home_dir?: string;
  hub_dir?: string;
  set_by?: string | null;
  staged?: string | number | boolean | null | unknown[] | Record<string, unknown>;
  status?: SecretStatus | null;
  value?: string | number | boolean | null | unknown[] | Record<string, unknown>;
  writable?: boolean;
  xet_dir?: string;
}

/** One setting's entry in `GET /admin/config` (S-2.6). */
export interface SettingEntry {
  default: string | number | boolean | null | unknown[] | Record<string, unknown>;
  source: Source;
  applies: Applies;
  changeable: boolean;
  exists?: boolean;
  free_bytes?: number | null;
  hint?: string | null;
  home_dir?: string;
  hub_dir?: string;
  set_by?: string | null;
  status?: SecretStatus | null;
  value?: string | number | boolean | null | unknown[] | Record<string, unknown>;
  writable?: boolean;
  xet_dir?: string;
}

/** `GET /admin/settings/{section}`'s answer (E-1.7). */
export interface SettingsSection {
  revision: string;
  section: string;
  settings: Record<string, SectionSetting>;
}

/** A section write's answers, for the OpenAPI document only. */
export type SettingsSectionResult = SettingsSectionStaged | DryRunAnswer;

/** A section write's answer (E-1.6, E-1.7): the staged files and the section as it now reads. */
export interface SettingsSectionStaged {
  staged: string[];
  revision: string;
  section: string;
  settings: Record<string, SectionSetting>;
}

/** The section's settings by key, as get_config's config has them under the section (a key as "***", a new key's text or null). */
export type SettingsSectionValues = Record<string, unknown>;

/** Where a setting's value comes from (S-2.2). */
export type Source = "command_line" | "file" | "environment" | "stored" | "default";

/** `PUT /admin/config`'s answer (S-2.7). */
export interface StageAnswer {
  staged: string[];
  revision: string;
  kept_from_disk?: string[];
  secrets_missing?: string[];
}

/** A whole configuration to stage (S-2.7). */
export interface StageRequest {
  config: Record<string, unknown>;
  force?: boolean | null;
}

/** `PUT /admin/config`'s answers, for the OpenAPI document only: the staged files, or a dry run's changes (E-1.4). */
export type StageResult = StageAnswer | DryRunAnswer;

/** Who staged a change (E-1.15), as the change log's `by` (E-1.19). */
export interface StagedBy {
  kind: StagedByKind;
  name: string | null;
  via: StagedVia;
}

/** Who a caller is (E-1.19's `kind`). */
export type StagedByKind = "page" | "gateway_key";

/** One change a staged edit makes (S-2.8). */
export interface StagedChange {
  path: string;
  running: string | number | boolean | null | unknown[] | Record<string, unknown>;
  pending: string | number | boolean | null | unknown[] | Record<string, unknown>;
  applies: Applies;
  staged_by: StagedBy | null;
  restart_required: boolean;
  needs_secret: boolean;
  secret?: boolean;
}

/** How a change came (E-1.19's `via`). */
export type StagedVia = "admin_api";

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
