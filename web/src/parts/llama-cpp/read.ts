// Reading the llama.cpp routes' answers (S-20.31), in the shapes of
// docs/openapi.json (web/src/types/api.ts): `GET /admin/llama/update`
// (S-13.24), `GET /admin/llama/backend` (S-13.31), `GET
// /admin/llama/release-notes` (S-13.28), the job they share (S-13.26) and a
// refusal's error envelope (C-11.1). A missing field, or one of another
// kind, reads as empty and never breaks the section. Release-note links are
// kept only when they go to GitHub (S-13.30); any other is plain text.

import type { JobState, LlamaBuilds, LlamaJob, LlamaReleaseChange, LlamaReleaseNotes, LlamaUpdate, Operation } from "../../types/api.ts";

/** The llama.cpp job (S-13.26), as the section uses it. */
export interface Job {
  readonly state: JobState;
  readonly operation: Operation | null;
  readonly message: string | null;
  readonly toTag: string | null;
  readonly reloadRequired: boolean;
  readonly error: string | null;
  /** From 0 to 1, or `null`. */
  readonly progress: number | null;
}

/** No job yet. */
export const IDLE: Job = { state: "idle", operation: null, message: null, toTag: null, reloadRequired: false, error: null, progress: null };

/** `GET /admin/llama/update` (S-13.24). */
export interface Update {
  /** `config_file`, `env`, `own`, `path` or `none` (S-13.22). */
  readonly source: string;
  readonly reason: string | null;
  readonly installedTag: string | null;
  readonly backend: string | null;
  readonly latestTag: string | null;
  readonly updateAvailable: boolean;
  readonly ageDays: number | null;
  readonly updateSize: number | null;
  /** Why the latest release could not be looked up. */
  readonly error: string | null;
  readonly job: Job;
}

/** One build of the latest release (S-13.31). */
export interface BuildOption {
  readonly backend: string;
  readonly available: boolean;
  readonly reason: string | null;
  readonly tag: string;
  /** Its file's name, such as `llama-b12620-bin-win-cuda-12.4-x64.zip`, or `null`. */
  readonly asset: string | null;
  readonly size: number | null;
}

/** `GET /admin/llama/backend` (S-13.31). */
export interface Builds {
  readonly source: string;
  /** The installed build, or `null`. */
  readonly backend: string | null;
  /** The automatic choice on this computer. */
  readonly automatic: string;
  readonly options: readonly BuildOption[];
  readonly error: string | null;
  readonly job: Job;
}

/** A link of a change: to GitHub, else `url` is `null` and the label is plain text. */
export interface Link {
  readonly label: string;
  readonly url: string | null;
}

/** One change (S-13.29). */
export interface Change {
  readonly summary: string;
  readonly links: readonly Link[];
}

/** `GET /admin/llama/release-notes` (S-13.28). */
export interface Notes {
  readonly matched: boolean;
  readonly changes: readonly Change[];
  readonly total: number;
  readonly truncated: boolean;
  readonly releaseUrl: string | null;
  readonly error: string | null;
}

/** A refusal's code (`""` when none) and message. */
export interface Refusal {
  readonly code: string;
  readonly message: string;
}

const STATES: readonly JobState[] = ["idle", "running", "success", "error"];
const OPERATIONS: readonly Operation[] = ["install", "update", "switch"];

/** Only links whose address starts with this are links (S-13.30). */
const GITHUB = "https://github.com/";

/** `value` as an object's fields, or `undefined`. */
function fields<T>(value: unknown): Partial<Record<keyof T, unknown>> | undefined {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Partial<Record<keyof T, unknown>>) : undefined;
}

/** `value` when it is text, else `null`. */
function text(value: unknown): string | null {
  return typeof value === "string" ? value : null;
}

/** `value` when it is a whole number at least 0, else `null`. */
function count(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 ? value : null;
}

/** `value` when it is one of `known`, else `null`. */
function oneOf<T extends string>(value: unknown, known: readonly T[]): T | null {
  return known.find((one) => one === value) ?? null;
}

/** The job, or [`IDLE`] when it is none. */
export function readJob(value: unknown): Job {
  const job = fields<LlamaJob>(value);
  if (job === undefined) {
    return IDLE;
  }
  const progress = job.progress;
  return {
    state: oneOf(job.state, STATES) ?? "idle",
    operation: oneOf(job.operation, OPERATIONS),
    message: text(job.message),
    toTag: text(job.to_tag),
    reloadRequired: job.reload_required === true,
    error: text(job.error),
    progress: typeof progress === "number" && Number.isFinite(progress) ? Math.min(1, Math.max(0, progress)) : null,
  };
}

/** A `GET /admin/llama/update` answer, or `undefined` when it is none. */
export function readUpdate(value: unknown): Update | undefined {
  const answer = fields<LlamaUpdate>(value);
  if (answer === undefined) {
    return undefined;
  }
  return {
    source: text(answer.source) ?? "none",
    reason: text(answer.reason),
    installedTag: text(answer.installed_tag),
    backend: text(answer.backend),
    latestTag: text(answer.latest_tag),
    updateAvailable: answer.update_available === true,
    ageDays: count(answer.age_days),
    updateSize: count(answer.update_size_bytes),
    error: text(answer.error),
    job: readJob(answer.job),
  };
}

/** One build, or `undefined` when it names none. */
function readOption(value: unknown): BuildOption | undefined {
  const option = fields<LlamaBuilds["options"][number]>(value);
  const backend = text(option?.backend);
  if (option === undefined || backend === null || backend === "") {
    return undefined;
  }
  return {
    backend,
    available: option.available === true,
    reason: text(option.unavailable_reason),
    tag: text(option.release_tag) ?? "",
    asset: text(option.asset),
    size: count(option.download_size_bytes),
  };
}

/** A `GET /admin/llama/backend` answer, or `undefined` when it is none. */
export function readBuilds(value: unknown): Builds | undefined {
  const answer = fields<LlamaBuilds>(value);
  if (answer === undefined) {
    return undefined;
  }
  const options = Array.isArray(answer.options) ? answer.options : [];
  return {
    source: text(answer.source) ?? "none",
    backend: text(answer.backend),
    automatic: text(answer.automatic) ?? "auto",
    options: options.map(readOption).filter((option) => option !== undefined),
    error: text(answer.error),
    job: readJob(answer.job),
  };
}

/** `url` when it goes to GitHub, else `null`. */
function github(url: unknown): string | null {
  return typeof url === "string" && url.startsWith(GITHUB) ? url : null;
}

/** One change, or `undefined` when it has no summary. */
function readChange(value: unknown): Change | undefined {
  const change = fields<LlamaReleaseChange>(value);
  const summary = text(change?.summary);
  if (change === undefined || summary === null) {
    return undefined;
  }
  const links = Array.isArray(change.links) ? change.links : [];
  return {
    summary,
    links: links.flatMap((link: unknown) => {
      const label = text(fields<{ label: string }>(link)?.label);
      return label === null ? [] : [{ label, url: github(fields<{ url: string }>(link)?.url) }];
    }),
  };
}

/** A `GET /admin/llama/release-notes` answer, or `undefined` when it is none. */
export function readNotes(value: unknown): Notes | undefined {
  const answer = fields<LlamaReleaseNotes>(value);
  if (answer === undefined) {
    return undefined;
  }
  const changes = Array.isArray(answer.changes) ? answer.changes : [];
  return {
    matched: answer.matched === true,
    changes: changes.map(readChange).filter((change) => change !== undefined),
    total: count(answer.total_changes) ?? 0,
    truncated: answer.truncated === true,
    releaseUrl: github(answer.release_url),
    error: text(answer.error),
  };
}

/** The error envelope's code and message (C-11.1), or `undefined`. */
export function readRefusal(value: unknown): Refusal | undefined {
  const error = fields<{ code: string; message: string }>(fields<{ error: unknown }>(value)?.error);
  const message = text(error?.message);
  return message === null ? undefined : { code: text(error?.code) ?? "", message };
}
