// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { Card, Cpu, Disk, DryRunAnswer } from "./api.ts";
import type { NamedEntry } from "./api-2.ts";
import type { Ram } from "./api-3.ts";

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
