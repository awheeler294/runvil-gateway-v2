// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { ApiKeyScope, Applies, DryRunAnswer, EndpointRow, EntryPending, Family } from "./api.ts";
import type { NamedEntry } from "./api-2.ts";

/** One key as the list shows it: never the key or its hash. */
export interface NamedKey {
  id: string;
  name: string;
  hint: string;
  created_at: string;
  expires_at: string | null;
  expired: boolean;
  scope: ApiKeyScope;
  last_used_at: string | null;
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

/** The slots, running requests, waiting requests and free slots of the loaded local models (S-21.21, decision 574). */
export interface Queue {
  capacity: number;
  active: number;
  queued: number;
  free: number;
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

/** Why a read starts again from the end of the log (S-21.6). */
export type Reset = "initial" | "cursor_stale" | "rotated" | "truncated";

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

/** The answer of `POST /models/load` and `POST /models/unload` (S-4.13). */
export interface RouterDone {
  success: boolean;
  model: string;
}

/** The model to load (S-4.13). */
export interface RouterLoadRequest {
  model: string;
}

/** One local model of `GET /models` (S-4.13). */
export interface RouterModel {
  id: string;
  object: string;
  status: RouterModelStatus;
}

/** `GET /models`'s answer (S-4.13). */
export interface RouterModelList {
  object: string;
  data: RouterModel[];
}

/** A model's state as llama-server's router gives it (S-4.13). */
export interface RouterModelStatus {
  value: string;
}

/** One scan folder in the report (S-19.18). */
export interface ScanFolder {
  path: string;
  subfolders: boolean;
  source: ScanFolderSource;
  status: ScanFolderStatus;
  models: string[];
}

/** Where a scan folder comes from (S-1.5, S-19.18). */
export type ScanFolderSource = "file" | "command_line";

/** A scan folder's status (S-19.18). */
export type ScanFolderStatus = "ok" | "missing" | "permission_denied" | "unreadable" | "partial" | "slow";

/** One secret as `GET /admin/secrets` shows it (E-1.14). */
export interface Secret {
  name: string;
  status: SecretStatus;
  hint: string | null;
  variable: string | null;
  used_by: string[];
  changeable: boolean;
  pending: EntryPending | null;
}

/** `GET /admin/secrets`' answer (E-1.14). */
export interface SecretList {
  revision: string;
  secrets: Secret[];
}

/** `PUT /admin/secrets/{name}`'s body, for the OpenAPI document only: the route reads the body itself. */
export interface SecretRequest {
  value: string;
  variable?: string | null;
}

/** A write's answers, for the OpenAPI document only. */
export type SecretResult = SecretStaged | DryRunAnswer;

/** A write's answer (E-1.6). */
export interface SecretStaged {
  staged: string[];
  revision: string;
  secret: Secret;
}

/** A secret's state (S-2.12). */
export type SecretStatus = "set" | "missing" | "reenter";

/** One setting of a section (E-1.7): its entry as `GET /admin/config` gives it, and its staged value when a staged edit changes it. */
export interface SectionSetting {
  default: string | number | boolean | null | unknown[] | Record<string, unknown>;
  source: Source;
  applies: Applies;
  changeable: boolean;
  address?: string | null;
  error?: string | null;
  exists?: boolean;
  folders?: ScanFolder[] | null;
  free_bytes?: number | null;
  hint?: string | null;
  home_dir?: string;
  hub_dir?: string;
  set_by?: string | null;
  staged?: string | number | boolean | null | unknown[] | Record<string, unknown>;
  state?: State;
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
  address?: string | null;
  error?: string | null;
  exists?: boolean;
  folders?: ScanFolder[] | null;
  free_bytes?: number | null;
  hint?: string | null;
  home_dir?: string;
  hub_dir?: string;
  set_by?: string | null;
  state?: State;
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

/** `gpu_layers` as the settings write it. */
export type ShownLayers = number | string;

/** Where a setting's value comes from (S-2.2). */
export type Source = "command_line" | "file" | "environment" | "stored" | "default";

/** One log source (S-21.5). */
export interface Source2 {
  id: string;
  family: Family;
  label: string;
  path: string;
  size_bytes: number;
  modified_at: number;
  is_current: boolean;
}

/** A live-transcription model's entry (S-9.3, C-5.1): exactly these three fields, with no `context`, so the Harness client skips it (C-5.2). */
export interface SpeechModelListEntry {
  id: string;
  object: string;
  kind: string;
}

/** `speech` in `/admin/status`, in the existing Gateway's shape (S-23.6). */
export interface SpeechStatus {
  configured: boolean;
  ready: boolean;
  gpu: boolean;
}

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
export type StagedByKind = "page" | "gateway_key" | "named_key";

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

/** The tunnel's state, as `GET /admin/config` reports it (S-3.21). */
export type State = "off" | "starting" | "running" | "failed";

/** What a read found (S-21.6, S-21.9). */
export type Status = "ok" | "empty" | "unreadable";

/** Where a row stands (S-21.19). */
export type Status2 = "running" | "completed" | "error" | "cancelled";

/** `GET /admin/status`'s body: the contract's minimum (C-7.2), `models`, `loading_models` and `endpoints` (S-10.24), `speech` (S-23.6) and `version` (S-4.14). */
export interface StatusReport {
  profile: string | null;
  progress: ProgressSummary;
  models: string[];
  loading_models: string[];
  endpoints: EndpointRow[];
  speech: SpeechStatus;
  version: string;
}
