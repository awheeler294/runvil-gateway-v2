// The words of Add a model, Remote (S-20.19) and the Remote page (S-20.14):
// the kind chips and their counts, tier words, "live" or "stale", a
// context as "<n>K ctx", "Sheet generated <date, time> UTC", the ability
// chips. Plain rules, with no call and no page.

/** A kind chip: its words and the `kind` it filters by (`null` for All). */
export interface KindChip {
  readonly kind: string | null;
  readonly label: string;
}

/** The kind chips, in the spec's order (S-20.14, S-20.19). */
export const KINDS: readonly KindChip[] = [
  { kind: null, label: "All" },
  { kind: "chat", label: "Chat" },
  { kind: "image", label: "Image" },
  { kind: "video", label: "Video" },
  { kind: "transcription", label: "Speech to text" },
  { kind: "speech", label: "Text to speech" },
  { kind: "embedding", label: "Embedding" },
  { kind: "classifier", label: "Classify" },
];

/** The words for `kind`; one the page doesn't know shows as written. */
export function kindWord(kind: string): string {
  return KINDS.find((chip) => chip.kind === kind)?.label ?? kind;
}

/**
 * Each chip's count: how many of `items` (a provider's models' kinds, or
 * one model's kind in a list of one) have at least one of that kind, under
 * the chip's `kind`; `all` counts every item.
 */
export function kindCounts(items: readonly (readonly string[])[]): Record<string, number> {
  const counts: Record<string, number> = { all: items.length };
  for (const chip of KINDS) {
    if (chip.kind !== null) {
      const kind = chip.kind;
      counts[kind] = items.filter((kinds) => kinds.includes(kind)).length;
    }
  }
  return counts;
}

/** The tier chips' words (S-20.19). */
const TIERS: Readonly<Record<string, string>> = {
  prime: "Prime",
  subprime: "Subprime",
  niche: "Niche",
  aggregator: "Aggregator",
};

/** The words for `tier`; one the page doesn't know shows as written. */
export function tierWord(tier: string): string {
  return TIERS[tier] ?? tier;
}

/** "stale" only when the sheet says `stale`, else "live" (decision 457). */
export function liveWord(status: string): "live" | "stale" {
  return status === "stale" ? "stale" : "live";
}

/** The note on a stale provider (S-20.19). */
export const STALE_NOTE = "Catalog is stale. Models will populate once this provider is refreshed.";

/** The family box's first choice (S-20.19). */
export const ALL_FAMILIES = "All families";

/** A context as "<n>K ctx" or "<n>M ctx" (thousands and millions, one decimal for millions); `""` for none. */
export function contextLabel(tokens: number | null): string {
  if (tokens === null) {
    return "";
  }
  if (tokens < 1_000) {
    return `${tokens} ctx`;
  }
  const thousands = Math.round(tokens / 1_000);
  return thousands < 1_000 ? `${thousands}K ctx` : `${Math.round(tokens / 100_000) / 10}M ctx`;
}

/** Two digits. */
function two(value: number): string {
  return String(value).padStart(2, "0");
}

/** "Sheet generated <date> <time> UTC" for `generated_at`; as written when it isn't a date; `null` without one. */
export function generatedLabel(generatedAt: string | null): string | null {
  if (generatedAt === null) {
    return null;
  }
  const at = new Date(generatedAt);
  if (Number.isNaN(at.getTime())) {
    return `Sheet generated ${generatedAt}`;
  }
  const date = `${at.getUTCFullYear()}-${two(at.getUTCMonth() + 1)}-${two(at.getUTCDate())}`;
  return `Sheet generated ${date} ${two(at.getUTCHours())}:${two(at.getUTCMinutes())} UTC`;
}

/** A provider's count: "<n> models", "1 model", or "no models" (S-20.19). */
export function modelCount(count: number): string {
  if (count === 0) {
    return "no models";
  }
  return count === 1 ? "1 model" : `${count} models`;
}

/** The button opening a model's snapshots: "+<n> snapshots". */
export function snapshotsLabel(count: number): string {
  return count === 1 ? "+1 snapshot" : `+${count} snapshots`;
}

/** The add button: "＋ Add selected (<n> of <m>)". */
export function addSelectedLabel(ticked: number, of: number): string {
  return `＋ Add selected (${ticked} of ${of})`;
}

/** What a model can do, as the sheet says. */
export interface Abilities {
  readonly images: boolean;
  readonly pdf: boolean;
  readonly audio: boolean;
  readonly tools: boolean;
  readonly thinking: boolean;
}

/** The ability chips (S-20.19), in order. */
export function abilities(model: Abilities): string[] {
  const chips: [boolean, string][] = [
    [model.images, "Vision"],
    [model.pdf, "Docs"],
    [model.audio, "Audio"],
    [model.tools, "Tools"],
    [model.thinking, "Thinking"],
  ];
  return chips.filter(([has]) => has).map(([, word]) => word);
}
