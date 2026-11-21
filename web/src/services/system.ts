// The computer's memory, for the fit badges (S-20.10): the first graphics
// card's free and total memory and the computer's free memory, from the
// same `GET /admin/system` answers the hardware pills show (S-12.10,
// S-20.8; one call serves both, core/hardware.ts), and the owner's badge
// rule. One store the screens share; it watches the answers only while a
// screen watches it.

import { systemAnswers } from "../core/hardware.ts";
import { amount, field } from "../core/pill.ts";
import type { Card as CardAnswer, Disk, Ram, SystemReport } from "../types/api.ts";
import { type Watchable, makeStore } from "../core/store.ts";

/** The first card's memory, in bytes; `null` where the answer gives none. */
export interface Card {
  readonly free: number | null;
  readonly total: number | null;
}

/** What the badge needs. `undefined`: not known yet. */
export interface Memory {
  /** The first card; `null` when the computer has none. */
  readonly card: Card | null | undefined;
  /** The computer's free (available) memory, in bytes. */
  readonly ramFree: number | undefined;
}

/** The memory in a `GET /admin/system` answer; what it leaves out is `undefined`. */
export function readMemory(system: unknown): Memory {
  const cards = field<SystemReport>(system, "gpus");
  let card: Card | null | undefined;
  if (Array.isArray(cards)) {
    const first: unknown = cards[0];
    card =
      cards.length === 0
        ? null
        : {
            free: amount(field<CardAnswer>(first, "free_bytes")) ?? null,
            total: amount(field<CardAnswer>(first, "total_bytes")) ?? null,
          };
  }
  return { card, ramFree: amount(field<Ram>(field<SystemReport>(system, "ram"), "free_bytes")) };
}

/** `next`, keeping from `last` what `next` leaves out (S-20.8). */
export function merged(last: Memory, next: Memory): Memory {
  return {
    card: next.card === undefined ? last.card : next.card,
    ramFree: next.ramFree ?? last.ramFree,
  };
}

/** A fit badge (S-20.10): its words and its colour. */
export interface Fit {
  readonly label: "Fits GPU" | "Partial offload" | "CPU only" | "Too large";
  /** Green, amber or red, as the owner's design has them. */
  readonly tone: "ok" | "tight" | "no";
}

/** The design's headroom: a model needs its size × 1.2 (S-20.10). */
export const OVERHEAD = 1.2;

/**
 * The badge for a model of `sizeBytes` (S-20.10): with need = size × 1.2,
 * "Fits GPU" when need is below the first card's free memory, "Partial
 * offload" when below its total, "CPU only" when below the computer's free
 * memory, else "Too large". With no card, only the last two. A model not
 * downloaded has size 0 and follows the same rule (S-20.10 as written).
 * `undefined` when a figure the rule must compare is not known: the page
 * never guesses a badge.
 */
export function fitFor(sizeBytes: number, memory: Memory): Fit | undefined {
  if (!Number.isFinite(sizeBytes) || sizeBytes < 0 || memory.card === undefined) {
    return undefined;
  }
  const need = sizeBytes * OVERHEAD;
  const tiers: [number | null | undefined, Fit][] = [];
  if (memory.card !== null) {
    tiers.push([memory.card.free, { label: "Fits GPU", tone: "ok" }]);
    tiers.push([memory.card.total, { label: "Partial offload", tone: "tight" }]);
  }
  tiers.push([memory.ramFree, { label: "CPU only", tone: "tight" }]);
  for (const [room, fit] of tiers) {
    if (room === null || room === undefined) {
      return undefined;
    }
    if (need < room) {
      return fit;
    }
  }
  return { label: "Too large", tone: "no" };
}

/** A memory store reading the `/admin/system` answers of `system`. */
export function memoryStore(system: Watchable<unknown>): Watchable<Memory> {
  const made = makeStore<Memory>({ card: undefined, ramFree: undefined }, () =>
    system.watch((answer) => {
      if (answer !== undefined) {
        made.set(merged(made.store.now(), readMemory(answer)));
      }
    }),
  );
  return made.store;
}

/** The page's memory figures, from the answers the pills show. */
export const memory: Watchable<Memory> = memoryStore(systemAnswers);

/** The free space of `disk` (S-12.10: `free_gb`, in 10⁹ bytes), in bytes; `undefined` when left out. */
export function readDiskFree(system: unknown): number | undefined {
  const free = amount(field<Disk>(field<SystemReport>(system, "disk"), "free_gb"));
  return free === undefined ? undefined : free * 1e9;
}

/** The free disk space of the `/admin/system` answers of `system`, for "No disk space" (S-20.16); a value left out keeps the last. */
export function diskStore(system: Watchable<unknown>): Watchable<number | undefined> {
  const made = makeStore<number | undefined>(undefined, () =>
    system.watch((answer) => {
      const free = answer === undefined ? undefined : readDiskFree(answer);
      if (free !== undefined) {
        made.set(free);
      }
    }),
  );
  return made.store;
}

/** The page's free disk space, from the answers the pills show (S-20.8). */
export const diskFree: Watchable<number | undefined> = diskStore(systemAnswers);
