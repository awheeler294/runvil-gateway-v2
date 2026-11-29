// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { Card, Cpu, Disk } from "./api.ts";
import type { Ram } from "./api-3.ts";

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
