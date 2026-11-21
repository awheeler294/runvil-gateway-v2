// Discover's search rules (S-20.15), apart from drawing: what the box
// means, the calls a search makes, the results read from Hugging Face's
// answers (passed back unchanged by the Gateway, S-17.13, so every field is
// checked and a bad one never breaks the list), and the list's head.

import type { PathOf } from "../../core/api.ts";

/** What the box asks for. */
export type Input = { readonly kind: "repo"; readonly owner: string; readonly name: string } | { readonly kind: "words"; readonly q: string };

/** The first path parts that are a site section, not an owner. */
const SECTIONS = new Set(["models", "datasets", "spaces", "collections", "blog", "docs", "posts"]);

/** Whether `part` may be an owner or a name: not empty and not only dots (S-17.14). */
const named = (part: string | undefined): part is string => part !== undefined && part !== "" && !/^\.+$/.test(part);

/** `owner/name` of letters, digits, `_`, `.` and `-`. */
const PAIR = /^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)$/;

/** What `text` asks for: a pasted link or `owner/name` opens that repo; anything else is words. */
export function parseInput(text: string): Input {
  const trimmed = text.trim();
  const link = /^https:\/\/(?:huggingface\.co|hf\.co)\/([^?#]*)/i.exec(trimmed);
  if (link !== null) {
    const parts = (link[1] ?? "").split("/").filter((part) => part !== "");
    const from = SECTIONS.has((parts[0] ?? "").toLowerCase()) ? 1 : 0;
    const owner = parts[from];
    const name = parts[from + 1];
    if (named(owner) && named(name)) {
      return { kind: "repo", owner, name };
    }
    return { kind: "words", q: owner !== undefined && name !== undefined ? trimmed : parts.join(" ") };
  }
  const pair = PAIR.exec(trimmed);
  if (pair !== null && named(pair[1]) && named(pair[2])) {
    return { kind: "repo", owner: pair[1], name: pair[2] };
  }
  return { kind: "words", q: trimmed };
}

/** The sort menu: its words and the search's `sort`. */
export const SORTS: readonly { readonly label: string; readonly value: string }[] = [
  { label: "Most downloads", value: "downloads" },
  { label: "Trending", value: "trendingScore" },
  { label: "Newest", value: "lastModified" },
];

/** The type chips after "All", each with its `pipeline_tag` searches. */
export const CHIPS: readonly { readonly label: string; readonly tags: readonly string[] }[] = [
  { label: "Chat", tags: ["text-generation"] },
  { label: "Embedding", tags: ["feature-extraction", "sentence-similarity"] },
  { label: "Reranker", tags: ["text-classification"] },
  { label: "STT", tags: ["automatic-speech-recognition"] },
  { label: "Image", tags: ["text-to-image"] },
  { label: "TTS", tags: ["text-to-speech"] },
];

/** The "All" chip. */
export const ALL = "All";

/** The ticked chips after pressing `pressed`: "All" unticks the others; a chip toggles. */
export function chipsAfter(ticked: readonly string[], pressed: string): string[] {
  if (pressed === ALL) {
    return [];
  }
  return ticked.includes(pressed) ? ticked.filter((one) => one !== pressed) : [...ticked, pressed];
}

/** How many results one search asks for. */
export const LIMIT = 100;

/** The search calls for `q`, `sort` and the ticked chips: one per chip tag, or one with none. */
export function searchPaths(q: string, sort: string, ticked: readonly string[]): PathOf<"GET">[] {
  const query = new URLSearchParams();
  if (q !== "") {
    query.set("q", q);
  }
  query.set("filter", "gguf");
  query.set("sort", sort);
  query.set("direction", "-1");
  query.set("limit", String(LIMIT));
  query.set("full", "true");
  const tags = CHIPS.filter((chip) => ticked.includes(chip.label)).flatMap((chip) => chip.tags);
  const base: `/admin/hf/search?${string}` = `/admin/hf/search?${query.toString()}`;
  return tags.length === 0 ? [base] : tags.map((tag): PathOf<"GET"> => `${base}&pipeline_tag=${encodeURIComponent(tag)}`);
}

/** One result, as the list shows it. */
export interface Result {
  /** `owner/name`. */
  readonly id: string;
  readonly owner: string;
  readonly name: string;
  readonly likes: number | null;
  readonly downloads: number | null;
  /** The last update as `YYYY-MM-DD`. */
  readonly updated: string | null;
}

/** `value[key]` when `value` is an object. */
export function at(value: unknown, key: string): unknown {
  return value !== null && typeof value === "object" && !Array.isArray(value) ? (value as Record<string, unknown>)[key] : undefined;
}

/** `value` when it is a whole number that is not negative. */
function count(value: unknown): number | null {
  return typeof value === "number" && Number.isInteger(value) && value >= 0 ? value : null;
}

/** A date text's day, `YYYY-MM-DD`, or `null`. */
export function dateText(value: unknown): string | null {
  if (typeof value !== "string" || value === "") {
    return null;
  }
  const time = Date.parse(value);
  return Number.isNaN(time) ? null : new Date(time).toISOString().slice(0, 10);
}

/** A count in short form (1.2K, 3.4M), as the design shows downloads. */
export function compact(value: number | null): string | null {
  return value === null ? null : new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 }).format(value);
}

/** One search result or model page, or `undefined` without an `owner/name` id. */
export function readResult(value: unknown): Result | undefined {
  const raw = at(value, "id") ?? at(value, "modelId");
  const pair = typeof raw === "string" ? /^([^/]+)\/([^/]+)$/.exec(raw) : null;
  if (pair === null || !named(pair[1]) || !named(pair[2])) {
    return undefined;
  }
  return {
    id: pair[0],
    owner: pair[1],
    name: pair[2],
    likes: count(at(value, "likes")),
    downloads: count(at(value, "downloads")),
    updated: dateText(at(value, "lastModified")),
  };
}

/** The results of several searches' answers, in order, each repo once (letter case ignored). */
export function mergeResults(answers: readonly unknown[]): Result[] {
  const seen = new Set<string>();
  const results: Result[] = [];
  for (const answer of answers) {
    if (!Array.isArray(answer)) {
      continue;
    }
    for (const item of answer) {
      const result = readResult(item);
      if (result !== undefined && !seen.has(result.id.toLowerCase())) {
        seen.add(result.id.toLowerCase());
        results.push(result);
      }
    }
  }
  return results;
}

/** The repos (lower case) a downloaded library row is a version of (S-20.15's mark). */
export function downloadedRepos(rows: readonly { readonly repo: string | null; readonly downloaded: boolean }[]): Set<string> {
  const repos = new Set<string>();
  for (const row of rows) {
    if (row.downloaded && row.repo !== null) {
      const colon = row.repo.lastIndexOf(":");
      repos.add((colon >= 0 ? row.repo.slice(0, colon) : row.repo).toLowerCase());
    }
  }
  return repos;
}

/** What the list's head knows. */
export interface Head {
  readonly searching: boolean;
  /** Results found. */
  readonly count: number;
  /** A search came back with the most it asks for. */
  readonly capped: boolean;
  /** With "Fits my machine": results shown, and whether sizes are still checked. */
  readonly fit: { readonly shown: number; readonly checking: boolean } | null;
}

/** The list's head (S-20.15, S-20.17). */
export function headText(head: Head): string {
  if (head.searching) {
    return "Searching Hugging Face…";
  }
  if (head.fit !== null) {
    return head.fit.checking
      ? `Checking sizes… ${head.fit.shown} of ${head.count} so far`
      : `${head.fit.shown} of ${head.count} fit this machine`;
  }
  if (head.capped) {
    return `Top ${head.count} results`;
  }
  return `${head.count} ${head.count === 1 ? "result" : "results"}`;
}

/** The page's own mark, in place of a publisher's picture. */
export const OWN_MARK = "icons/runvil-icon.png";

/** Where `owner`'s picture comes from: Hugging Face's avatar, or the page's mark once it failed (never asked again). */
export function pictureSource(owner: string, failed: ReadonlySet<string>): string {
  return failed.has(owner) ? OWN_MARK : avatarUrl(owner);
}

/** The publisher's picture (S-20.29): Hugging Face's avatar of `owner`, its name encoded as one path part. */
export function avatarUrl(owner: string): string {
  return `https://huggingface.co/api/avatars/${encodeURIComponent(owner)}`;
}
