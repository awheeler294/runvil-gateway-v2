// "Fits my machine" and "Recommended" (S-20.17), following the owner's
// design with the memory of S-20.8 and need = size × 1.2. Nothing is ever
// hidden or recommended on a guessed memory figure: without the card's
// figures the filter hides nothing and no version is recommended
// (OVERNIGHT-DECISIONS.md).

import { type Memory, OVERHEAD } from "../../services/system.ts";
import { fileLabel, isModelFile } from "./label.ts";
import { at } from "../../services/fields.ts";

/** Bytes per billion parameters in the guess ("<n>B" × 0.6 GB). */
const GUESS_PER_BILLION = 0.6e9;

/** A size guessed from the first "<n>B" in `name` (a whole word), or `null`. */
export function guessBytes(name: string): number | null {
  const found = /(?:^|[^A-Za-z0-9.])(\d+(?:\.\d+)?)B(?![A-Za-z0-9])/i.exec(name);
  const billions = found === null ? Number.NaN : Number(found[1]);
  return Number.isFinite(billions) && billions > 0 ? billions * GUESS_PER_BILLION : null;
}

/** A file's size in a model page (`size`, else `lfs.size`), or `undefined`. */
function sizeOf(file: unknown): number | undefined {
  for (const size of [at(file, "size"), at(at(file, "lfs"), "size")]) {
    if (typeof size === "number" && Number.isFinite(size) && size >= 0) {
      return size;
    }
  }
  return undefined;
}

/**
 * The smallest GGUF version of a model page (`?blobs=true`): the model
 * files of one quant label added up (projectors, calibration and helper
 * files left out); `null` when there is none with sizes.
 */
export function smallestVersion(page: unknown): number | null {
  const files = at(page, "siblings");
  if (!Array.isArray(files)) {
    return null;
  }
  const byLabel = new Map<string, number>();
  for (const file of files) {
    const path = at(file, "rfilename");
    const size = sizeOf(file);
    if (typeof path === "string" && size !== undefined && isModelFile(path)) {
      const label = fileLabel(path).toLowerCase();
      byLabel.set(label, (byLabel.get(label) ?? 0) + size);
    }
  }
  return byLabel.size === 0 ? null : Math.min(...byLabel.values());
}

/**
 * Whether "Fits my machine" hides a result named `name` whose smallest
 * version is `smallest` (`undefined`: not known yet; `null`: unreadable):
 * when that size (or, until known, the name's guess) × 1.2 exceeds the
 * card's total memory.
 */
export function hiddenByFit(name: string, smallest: number | null | undefined, memory: Memory): boolean {
  const total = memory.card?.total;
  if (total === null || total === undefined) {
    return false;
  }
  const size = smallest === undefined ? guessBytes(name) : smallest;
  return size !== null && size * OVERHEAD > total;
}

/**
 * The index of the recommended version: the largest whose need is below
 * the card's free memory, else the largest below its total; `null` for none.
 * A figure not known is passed over (S-20.17's "else").
 */
export function recommended(versions: readonly { readonly sizeBytes: number }[], memory: Memory): number | null {
  const card = memory.card;
  if (card === null || card === undefined) {
    return null;
  }
  for (const room of [card.free, card.total]) {
    if (room === null) {
      continue;
    }
    let best: number | null = null;
    versions.forEach((version, index) => {
      const bestSize = best === null ? -1 : (versions[best]?.sizeBytes ?? -1);
      if (version.sizeBytes * OVERHEAD < room && version.sizeBytes > bestSize) {
        best = index;
      }
    });
    if (best !== null) {
      return best;
    }
  }
  return null;
}
