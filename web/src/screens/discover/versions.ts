// A repo's version table (S-20.16, S-20.17, S-20.18), apart from drawing:
// the versions of `GET /admin/hf/model/{owner}/{name}/versions` (S-17.17),
// smallest first, each with its quant, "Recommended", "<n> parts", size,
// fit badge and action.

import type { ModelVersion, ModelVersions } from "../../types/api.ts";
import type { DownloadRow } from "../../services/downloads.ts";
import { percentOf, runningFor } from "../../services/downloads.ts";
import { loose } from "../../services/fields.ts";
import { type Fit, type Memory, fitFor } from "../../services/system.ts";
import { recommended } from "./fit.ts";

/** One version, as the page uses it. */
export interface Version {
  /** The path in the repo of its first file. */
  readonly file: string;
  readonly quant: string;
  readonly sizeBytes: number;
  /** What a download fetches, the projector included. */
  readonly downloadBytes: number;
  readonly downloaded: boolean;
}

/** `value` when it is a size, else `undefined`. */
function size(value: unknown): number | undefined {
  return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : undefined;
}

/** The versions of a `/versions` answer, smallest first; `undefined` without a `versions` list. */
export function readVersions(value: unknown): Version[] | undefined {
  const rows = loose<ModelVersions>(value).versions;
  if (!Array.isArray(rows)) {
    return undefined;
  }
  const versions: Version[] = [];
  for (const row of rows) {
    const entry = loose<ModelVersion>(row);
    const quant = entry.quant;
    const sizeBytes = size(entry.size_bytes);
    if (typeof quant !== "string" || quant === "" || sizeBytes === undefined) {
      continue;
    }
    const file = entry.file;
    versions.push({
      file: typeof file === "string" ? file : "",
      quant,
      sizeBytes,
      downloadBytes: size(entry.download_bytes) ?? sizeBytes,
      downloaded: entry.downloaded === true,
    });
  }
  // A stable sort keeps the Gateway's order between equal sizes.
  return versions.sort((a, b) => a.sizeBytes - b.sizeBytes);
}

const MIB = 1024 ** 2;
const GIB = 1024 ** 3;

/** A size in MiB below 1 GiB (whole), else in GiB (one decimal). */
export function sizeText(bytes: number): string {
  return bytes < GIB ? `${Math.round(bytes / MIB)} MiB` : `${(bytes / GIB).toFixed(1)} GiB`;
}

/** "<n> parts" when the file's name ends `-00001-of-<n>` (and n is 2 or more). */
export function partsText(file: string): string | null {
  const found = /-00001-of-(\d{5})\.gguf$/i.exec(file);
  const parts = found === null ? 0 : Number(found[1]);
  return parts >= 2 ? `${parts} parts` : null;
}

/** A row's action (S-20.16). */
export type Action =
  | { readonly kind: "progress"; readonly percent: number; readonly cancel: number | null; readonly cancelling: boolean }
  | { readonly kind: "downloaded" }
  | { readonly kind: "no-disk" }
  | { readonly kind: "download"; readonly busy: boolean };

/**
 * The action of `version`: progress and ✕ while `job` runs; "✓ Downloaded"
 * when downloaded; "No disk space" when its `download_bytes` exceed
 * `diskFree` (never on a guess); else "↓ Download" (`busy` while its start
 * is sent). ✕ cannot be pressed while its cancel is sent (`cancelling`).
 */
export function actionFor(
  version: Version,
  job: DownloadRow | undefined,
  starting: boolean,
  diskFree: number | undefined,
  cancelling = false,
): Action {
  if (job !== undefined) {
    return { kind: "progress", percent: percentOf(job.fraction), cancel: job.id, cancelling };
  }
  if (version.downloaded) {
    return { kind: "downloaded" };
  }
  if (diskFree !== undefined && version.downloadBytes > diskFree) {
    return { kind: "no-disk" };
  }
  return { kind: "download", busy: starting };
}

/** One row of the table. */
export interface VersionRow {
  /** `owner/name:QUANT`, what "↓ Download" sends. */
  readonly source: string;
  readonly quant: string;
  readonly recommended: boolean;
  readonly parts: string | null;
  readonly size: string;
  readonly fit: Fit | null;
  readonly action: Action;
}

/** What the table depends on besides the versions. */
export interface TableInputs {
  readonly memory: Memory;
  readonly fitsOnly: boolean;
  readonly jobs: readonly DownloadRow[];
  /** Sources (lower case) whose start is being sent. */
  readonly starting: readonly string[];
  /** Jobs whose cancel is being sent. */
  readonly cancelling: readonly number[];
  readonly diskFree: number | undefined;
}

/** The table of `repo`: its rows and, with "Fits my machine", how many "Too large" rows are hidden. */
export function tableView(repo: string, versions: readonly Version[], inputs: TableInputs): { rows: VersionRow[]; hidden: number } {
  const best = recommended(versions, inputs.memory);
  const rows = versions.map((version, index): VersionRow => {
    const source = `${repo}:${version.quant}`;
    const job = runningFor(inputs.jobs, source);
    return {
      source,
      quant: version.quant,
      recommended: index === best,
      parts: partsText(version.file),
      size: sizeText(version.sizeBytes),
      fit: fitFor(version.sizeBytes, inputs.memory) ?? null,
      action: actionFor(
        version,
        job,
        inputs.starting.includes(source.toLowerCase()),
        inputs.diskFree,
        job?.id !== null && job?.id !== undefined && inputs.cancelling.includes(job.id),
      ),
    };
  });
  const shown = inputs.fitsOnly ? rows.filter((row) => row.fit?.label !== "Too large") : rows;
  return { rows: shown, hidden: rows.length - shown.length };
}
