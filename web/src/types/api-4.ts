// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { Applies, Card, Cpu, Disk, DryRunAnswer, EndpointRow, Family } from "./api.ts";
import type { LocalModelEntry2 } from "./api-2.ts";
import type { NamedEntry, ProgressSummary, Ram } from "./api-3.ts";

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

/** The running command that started last (S-18.36). */
export interface StatusActive {
  name: string;
  started_at: number;
}

/** Another running or waiting command (S-18.36). */
export interface StatusPending {
  name: string;
  queued_at: number;
}

/** The command queue's running and waiting commands (S-18.36). */
export interface StatusQueue {
  active: StatusActive | null;
  pending: StatusPending[];
}

/** `GET /admin/status`'s body: the contract's minimum (C-7.2), the fields of S-10.24, `speech` (S-23.6) and `version` (S-4.14). */
export interface StatusReport {
  profile: string | null;
  progress: ProgressSummary;
  models: string[];
  loading_models: string[];
  config_generation: string;
  supervised: boolean;
  model_allowlist: string[] | null;
  local_children: number;
  vram_gb: number;
  queue: StatusQueue;
  endpoints: EndpointRow[];
  speech: SpeechStatus;
  version: string;
  local_models: LocalModelEntry2[];
  loaded: string[];
  max_loaded_models: number;
  co_residency: string;
}

/** One entry (E-1.13). */
export interface SttModel {
  revision: string;
  stt_model: NamedEntry;
  running: Record<string, unknown> | null;
}

/** A removal's answers, for the OpenAPI document only. */
export type SttModelRemoveResult = SttModelRemovedStaged | DryRunAnswer;

/** What a removal removed (E-1.13). */
export interface SttModelRemoved {
  stt_model: string;
  profiles: string[];
}

/** A removal's answer (E-1.13). */
export interface SttModelRemovedStaged {
  staged: string[];
  revision: string;
  removed: SttModelRemoved;
}

/** A write's answer (E-1.6). */
export interface SttModelStaged {
  staged: string[];
  revision: string;
  stt_model: NamedEntry;
}

/** A [[stt_model]] entry's keys, as get_config's config has them: name, role (interim or final), source, sha256, and the accepted vram_gb and dominion. */
export type SttModelValues = Record<string, unknown>;

/** A write's answers, for the OpenAPI document only. */
export type SttModelWriteResult = SttModelStaged | DryRunAnswer;

/** The list (E-1.13). */
export interface SttModels {
  revision: string;
  stt_models: NamedEntry[];
}

/** A read's answers. */
export type SttModelsRead = SttModels | SttModel;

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

/** The model to check (S-9.20). */
export interface ValidateRequest {
  model: string;
  allow_partial_fit?: boolean;
  keep_loaded?: boolean;
  return_chat_template?: boolean;
}

/** `POST /admin/validate-model`'s answer (S-9.21). */
export interface ValidatedModel {
  valid: boolean;
  message: string;
  model: string;
  loaded: boolean;
  gguf: boolean;
  vision: boolean;
  embedding: boolean;
  native_context: number | null;
  layer_count: number | null;
  expert_layer_count: number | null;
  chat_template: string | null;
  quant: string | null;
  downloaded: boolean;
  fits: boolean | null;
  estimate: Record<string, unknown> | null;
  would_unload: string[];
  busy: boolean;
}

/** One variable (S-2.3). */
export interface Variable {
  name: string;
  set: boolean;
  hint: string | null;
  used_by: string[];
}

/** C-6.1's answer. */
export interface WebSearchReply {
  query: string;
  results: WebSearchResult[];
}

/** A web search (C-6.1). */
export interface WebSearchRequest {
  query: string;
  count?: number | null;
  country?: string | null;
  exclude_domains?: string[] | null;
  freshness?: string | null;
  include_domains?: string[] | null;
  safesearch?: string | null;
  search_lang?: string | null;
}

/** One cleaned result, its fields in C-6.1's order. */
export interface WebSearchResult {
  title: string;
  url: string;
  description: string;
  extra_snippets: string[];
  age?: string | null;
  site_name?: string | null;
}
