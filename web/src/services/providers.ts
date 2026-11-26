// The plain rules of Add a model, Remote (S-20.19, S-20.20, S-16.32): which
// providers the page offers (decision 451; Anthropic, in its own format,
// since 16.13, decision 477), a
// provider's models newest first, its type and family boxes, snapshot
// groups, "✓ Added" and "✓ Key set" as in effect, what "connected" means
// (decision 452), and the connect's body. No call and no page.

import { at, list } from "./fields.ts";
import type { SheetModel, SheetProvider } from "./sheet-read.ts";
import { KINDS } from "./sheet-words.ts";

export type Model = SheetModel;
export type Provider = SheetProvider;

/**
 * Whether Google Gemini is offered now, connected at its OpenAI-style
 * address (S-16.25): offered, the owner's answer to PLAN-34a.md question 3
 * (decision 477).
 */
export const OFFER_GEMINI = true;

/** The choice above, for the tests to try either answer. */
export interface OfferChoices {
  readonly offerGemini: boolean;
}

/** How a provider is listed: offered, or left out. */
export type Offer = "offered" | "hidden";

/** Google's OpenAI-style address's host (S-16.25). */
const GEMINI_HOST = "generativelanguage.googleapis.com";

/** Whether `provider` is Google Gemini: by its name, or its OpenAI-style address. */
function isGemini(provider: Provider): boolean {
  if (provider.name === "gemini") {
    return true;
  }
  try {
    return provider.openaiBaseUrl !== null && new URL(provider.openaiBaseUrl).hostname === GEMINI_HOST;
  } catch {
    return false;
  }
}

/**
 * The format of `provider`'s built-in connection (`supported`, S-16.25):
 * Anthropic's also known by name before the connections are read; a
 * provider not in the list connects the OpenAI way. Only the list's own
 * entries count (a provider named `constructor` is not in it).
 */
export function formatOf(provider: Provider, supported: Readonly<Record<string, string>>): string {
  const listed = Object.hasOwn(supported, provider.name) ? supported[provider.name] : undefined;
  return typeof listed === "string" ? listed : provider.name === "anthropic" ? "anthropic" : "openai";
}

/** Whether `provider` connects in Anthropic's own format, at its built-in address (decision 477). */
function ownFormat(provider: Provider, supported: Readonly<Record<string, string>>): boolean {
  return formatOf(provider, supported) === "anthropic";
}

/**
 * How `provider` is listed (decision 451, 16.13): every provider of the
 * sheet the page can connect. Anthropic is offered in its own format
 * (decision 477, question 1); Gemini at its OpenAI-style address (decision
 * 482). A provider whose built-in format is OpenAI's stays listed with no
 * OpenAI-style address, and is refused when added (S-16.32). One whose
 * built-in format is another of its own is offered the OpenAI way when the
 * sheet gives an OpenAI-style address, else left out: the Gateway can't
 * talk to it at all.
 */
export function offerOf(provider: Provider, supported: Readonly<Record<string, string>>, choices: OfferChoices = { offerGemini: OFFER_GEMINI }): Offer {
  if (isGemini(provider)) {
    return choices.offerGemini ? "offered" : "hidden";
  }
  const format = formatOf(provider, supported);
  return format === "openai" || format === "anthropic" || provider.openaiBaseUrl !== null ? "offered" : "hidden";
}

/** A release date's text when it is one (`YYYY-MM-DD`), else `null`. */
function dateOf(model: Model): string | null {
  return model.releasedAt !== null && /^\d{4}-\d{2}-\d{2}/.test(model.releasedAt) ? model.releasedAt : null;
}

/** `models` newest `released_at` first; undated ones last; ties in the sheet's order. */
export function newestFirst(models: readonly Model[]): Model[] {
  return models
    .map((model, index) => ({ model, index, date: dateOf(model) }))
    .sort((a, b) => {
      if (a.date !== b.date) {
        if (a.date === null) {
          return 1;
        }
        if (b.date === null) {
          return -1;
        }
        return a.date < b.date ? 1 : -1;
      }
      return a.index - b.index;
    })
    .map((entry) => entry.model);
}

/** The type box's kinds: those `models` have, Chat first, then the chips' order, then others as found. */
export function kindsOf(models: readonly Model[]): string[] {
  const found = new Set(models.map((model) => model.kind));
  const known = KINDS.map((chip) => chip.kind).filter((kind): kind is string => kind !== null && found.has(kind));
  const others = [...found].filter((kind) => !known.includes(kind));
  return [...known, ...others];
}

/** The family box's families (after "All families"): each once, by name, letter case ignored. */
export function familiesOf(models: readonly Model[]): string[] {
  const families = new Set(models.map((model) => model.family).filter((family) => family !== null));
  return [...families].sort((a, b) => a.localeCompare(b, "en", { sensitivity: "base" }));
}

/** The models of `kind` and `family` (`null`: all), in their order. */
export function visibleModels(models: readonly Model[], kind: string | null, family: string | null): Model[] {
  return models.filter((model) => (kind === null || model.kind === kind) && (family === null || model.family === family));
}

/** A snapshot of a model, with its label (its `variant`, else its name). */
export interface Snapshot extends Model {
  readonly label: string;
}

/** A model and the dated snapshots or variants grouped under it, each newest first. */
export interface ModelGroup {
  readonly model: Model;
  readonly snapshots: readonly Snapshot[];
}

/** The model `model` is a snapshot of, following `variant_of` among `byId`; `undefined` when it is its own. */
function rootOf(model: Model, byId: ReadonlyMap<string, Model>): Model | undefined {
  const seen = new Set([model.id]);
  let parent = model.variantOf === null ? undefined : byId.get(model.variantOf);
  while (parent !== undefined && !seen.has(parent.id)) {
    seen.add(parent.id);
    const next = parent.variantOf === null ? undefined : byId.get(parent.variantOf);
    if (next === undefined) {
      return parent;
    }
    parent = next;
  }
  return undefined;
}

/**
 * `models` grouped (S-20.19): a model that is a snapshot or variant of
 * another listed one (`variant_of`, followed to the first that is none)
 * goes under it; one whose `variant_of` is not listed, or goes round in a
 * circle, stands on its own. Groups and snapshots newest first.
 */
export function groupSnapshots(models: readonly Model[]): ModelGroup[] {
  const byId = new Map(models.map((model) => [model.id, model]));
  const under = new Map<string, Snapshot[]>();
  const tops: Model[] = [];
  for (const model of newestFirst(models)) {
    const root = rootOf(model, byId);
    if (root === undefined) {
      tops.push(model);
    } else {
      const snapshots = under.get(root.id) ?? [];
      snapshots.push({ ...model, label: model.variant ?? model.displayName });
      under.set(root.id, snapshots);
    }
  }
  return tops.map((model) => ({ model, snapshots: under.get(model.id) ?? [] }));
}

/** A connection in effect, as these rules need it (`GET /admin/endpoints`). */
export interface InEffect {
  readonly id: string;
  readonly status: string;
  readonly models: readonly { readonly upstream: string }[];
}

/** "✓ Added": the provider's connection in effect serves the model (S-20.19, S-20.20). */
export function isAdded(provider: string, model: string, effect: readonly InEffect[]): boolean {
  return effect.some((one) => one.id === provider && one.models.some((served) => served.upstream === model));
}

/** "✓ Key set": the provider's connection in effect has its key (S-20.19). */
export function keySet(provider: string, effect: readonly InEffect[]): boolean {
  return effect.some((one) => one.id === provider && one.status === "set");
}

/**
 * The connections of the staged edit (`GET /admin/config-pending`'s
 * `config`): their ids; `null` when nothing is staged.
 */
export function stagedEndpointIds(config: unknown): string[] | null {
  if (config === null || config === undefined) {
    return null;
  }
  return list(at(config, "endpoint"))
    .map((entry) => at(entry, "id"))
    .filter((id): id is string => typeof id === "string");
}

/**
 * Whether `provider` is connected for "＋ Add selected" (decision 452): in
 * the staged edit when one is staged (a connection staged there counts; a
 * staged removal does not), else in effect.
 */
export function isConnected(provider: string, effect: readonly InEffect[], staged: readonly string[] | null): boolean {
  return staged === null ? effect.some((one) => one.id === provider) : staged.includes(provider);
}

/** S-20.20's words for Connect with an empty box. */
export const EMPTY_KEY = "Enter a key to connect.";

/** S-16.32's refusal for a provider with no OpenAI-style address, or `null` when it has one. */
export function noOpenAiAddress(provider: Provider): string | null {
  return provider.openaiBaseUrl === null ? `${provider.displayName} has no OpenAI-compatible endpoint` : null;
}

/** The body of `POST /admin/endpoints/{id}` (S-16.27). */
export interface ConnectBody {
  readonly base_url?: string;
  readonly api_key?: string;
  readonly models: readonly string[];
}

/** What "＋ Add selected" or Connect does next. */
export type ConnectStep =
  /** Nothing ticked. */
  | { readonly kind: "nothing" }
  /** Open the key box (S-20.20). */
  | { readonly kind: "ask-key" }
  /** Show `message` at once; nothing is sent. */
  | { readonly kind: "refused"; readonly message: string }
  /** Send `body` to `POST /admin/endpoints/{id}`. */
  | { readonly kind: "send"; readonly id: string; readonly body: ConnectBody };

/**
 * The next step for the ticked models `ticked` of `provider` (S-20.20,
 * S-16.32): a provider already connected (decision 452) gets only the
 * models; otherwise a provider with no OpenAI-style address is refused at
 * once, the key box opens (`key` null), an empty key is refused, and a
 * typed key goes with the address and the models. Anthropic (its built-in
 * format in `supported`) needs no OpenAI-style address and is sent none,
 * so the Gateway connects it at its own address in its own format
 * (decision 477, question 1). Only the provider's own models are sent,
 * each once.
 */
export function connectStep(
  provider: Provider,
  ticked: readonly string[],
  connected: boolean,
  key: string | null,
  supported: Readonly<Record<string, string>> = {},
): ConnectStep {
  const ids = new Set(provider.models.map((model) => model.id));
  const models = [...new Set(ticked)].filter((id) => ids.has(id));
  if (models.length === 0) {
    return { kind: "nothing" };
  }
  if (connected) {
    return { kind: "send", id: provider.name, body: { models } };
  }
  const own = ownFormat(provider, supported);
  if (!own && provider.openaiBaseUrl === null) {
    return { kind: "refused", message: `${provider.displayName} has no OpenAI-compatible endpoint` };
  }
  if (key === null) {
    return { kind: "ask-key" };
  }
  if (key.trim() === "") {
    return { kind: "refused", message: EMPTY_KEY };
  }
  if (own || provider.openaiBaseUrl === null) {
    return { kind: "send", id: provider.name, body: { api_key: key, models } };
  }
  return { kind: "send", id: provider.name, body: { base_url: provider.openaiBaseUrl, api_key: key, models } };
}

/** The key box's label (S-20.20). */
export function keyLabel(displayName: string): string {
  return `${displayName} API key`;
}

/** The key box's placeholder (S-20.20). */
export function keyPlaceholder(displayName: string): string {
  return `Paste your ${displayName} API key`;
}

/** The note under the key box, in the spec's words (S-20.20). */
export const KEY_NOTE = "The key is kept by the Gateway, encrypted, and never shown again.";

/** Remove's question, asked in the page's own panel (S-20.20; the approved sketch's words, decision 480). */
export function removeQuestion(name: string, models: number): string {
  return `Remove ${name}? Its key and its ${models} model${models === 1 ? "" : "s"} are removed when you apply the changes.`;
}

/**
 * Whether "Remove" is offered beside "✓ Key set" (S-20.19, S-20.20): the
 * connection is in effect, and, when an edit is staged, its removal is not
 * already staged (`staged`: the staged edit's connections, as
 * `stagedEndpointIds` gives them).
 */
export function canRemove(provider: string, effect: readonly InEffect[], staged: readonly string[] | null): boolean {
  return effect.some((one) => one.id === provider) && (staged === null || staged.includes(provider));
}
