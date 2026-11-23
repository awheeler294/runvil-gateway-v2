// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

import type { Applies, Card, Cpu, Disk, ProgressSummary, Ram } from "./api.ts";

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

/** Where a setting's value comes from (S-2.2). */
export type Source = "command_line" | "file" | "environment" | "stored" | "default";

/** `PUT /admin/config`'s answer (S-2.7). */
export interface StageAnswer {
  staged: string[];
  revision: string;
}

/** A whole configuration to stage (S-2.7). */
export interface StageRequest {
  config: Record<string, unknown>;
  force?: boolean | null;
}

/** One change a staged edit makes (S-2.8). */
export interface StagedChange {
  path: string;
  running: string | number | boolean | null | unknown[] | Record<string, unknown>;
  pending: string | number | boolean | null | unknown[] | Record<string, unknown>;
  applies: Applies;
  secret?: boolean;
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

/** One variable (S-2.3). */
export interface Variable {
  name: string;
  set: boolean;
  hint: string | null;
  used_by: string[];
}
