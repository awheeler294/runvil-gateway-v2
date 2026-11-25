// The Runvil cloud model sheet (C-14.1) as the page reads it, field by
// field (decision 456): the page's generated types keep the sheet "as
// published", and here a provider or model with a bad field reads as empty
// or is left out, never breaking the list (S-20.19).

import { at, filled, list, objectOf, positive, text } from "./fields.ts";

/** One model of a provider, as the page uses it. */
export interface SheetModel {
  /** The provider's name for it (`id`), sent in `models` (S-20.20). */
  readonly id: string;
  readonly displayName: string;
  readonly family: string | null;
  /** The `id` of the model it is a dated snapshot or variant of. */
  readonly variantOf: string | null;
  readonly variant: string | null;
  /** `chat`, `embedding`, `classifier`, `speech`, `transcription`, `image` or `video`. */
  readonly kind: string;
  /** `context_window`, or `null` when the sheet gives none. */
  readonly context: number | null;
  /** `released_at` (`YYYY-MM-DD`), or `null`. */
  readonly releasedAt: string | null;
  readonly images: boolean;
  /** `pdf_input`. */
  readonly pdf: boolean;
  /** `audio_input`. */
  readonly audio: boolean;
  /** `tool_calling`. */
  readonly tools: boolean;
  /** `thinking.supported`. */
  readonly thinking: boolean;
}

/** One provider of the sheet. */
export interface SheetProvider {
  /** Its sheet name: the connection's `id` (S-20.20). */
  readonly name: string;
  readonly displayName: string;
  /** `prime`, `subprime`, `niche` or `aggregator`. */
  readonly tier: string;
  readonly status: string;
  /** Its OpenAI-style address, or `null` (S-16.32). */
  readonly openaiBaseUrl: string | null;
  readonly models: readonly SheetModel[];
}

/** The sheet. */
export interface Sheet {
  /** `generated_at`, or `null`. */
  readonly generatedAt: string | null;
  /** In the sheet's order. */
  readonly providers: readonly SheetProvider[];
}

/** A connection id (S-16.27): letters, digits, `-` and `_`. */
const ID = /^[A-Za-z0-9_-]+$/;

/** One model, or `undefined` without an `id`. */
function readModel(value: unknown): SheetModel | undefined {
  const id = filled(at(value, "id"));
  if (id === null) {
    return undefined;
  }
  return {
    id,
    displayName: filled(at(value, "display_name")) ?? id,
    family: filled(at(value, "family")),
    variantOf: filled(at(value, "variant_of")),
    variant: filled(at(value, "variant")),
    kind: filled(at(value, "kind")) ?? "chat",
    context: positive(at(value, "context_window")),
    releasedAt: filled(at(value, "released_at")),
    images: at(value, "images") === true,
    pdf: at(value, "pdf_input") === true,
    audio: at(value, "audio_input") === true,
    tools: at(value, "tool_calling") === true,
    thinking: at(at(value, "thinking"), "supported") === true,
  };
}

/** One provider, or `undefined` when it is not an object or its name can't be a connection's id. */
function readProvider(name: string, value: unknown): SheetProvider | undefined {
  if (!ID.test(name) || objectOf(value) === undefined) {
    return undefined;
  }
  return {
    name,
    displayName: filled(at(value, "display_name")) ?? name,
    tier: text(at(value, "tier"), ""),
    status: text(at(value, "status"), ""),
    openaiBaseUrl: filled(at(value, "openai_base_url")),
    models: list(at(value, "models"))
      .map(readModel)
      .filter((model) => model !== undefined),
  };
}

/** The sheet in `value` (`GET /admin/cloud-models`), or `undefined` without a `providers` object. */
export function readSheet(value: unknown): Sheet | undefined {
  const providers = objectOf(at(value, "providers"));
  if (providers === undefined) {
    return undefined;
  }
  return {
    generatedAt: filled(at(value, "generated_at")),
    providers: Object.entries(providers)
      .map(([name, provider]) => readProvider(name, provider))
      .filter((provider) => provider !== undefined),
  };
}
