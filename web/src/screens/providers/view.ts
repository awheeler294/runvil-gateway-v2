// What Add a model, Remote shows (S-20.19, S-20.20), from the sheet, the
// connections in effect and the screen's own choices, as plain values with
// no call and no page: the sheet's states ("Loading the cloud model
// sheet…", no sheet with Refresh, "Refreshing…"), "Sheet generated …",
// the kind chips with the number of providers of each kind, the provider
// rows (decision 451: Anthropic hidden until 29a-2, Gemini offered), and
// the chosen provider's panel: tier, count, "live" or "stale" (decision
// 457), the stale note, the type and family boxes, "＋ Add selected (<n>
// of <m>)", "✓ Key set", and its models newest first with their ticks,
// snapshot groups and "✓ Added" as in effect.

import { type InEffect, type Offer, familiesOf, groupSnapshots, isAdded, keySet, kindsOf, offerOf, visibleModels } from "../../services/providers.ts";
import type { SheetModel, SheetProvider } from "../../services/sheet-read.ts";
import type { SheetView } from "../../services/sheet.ts";
import {
  ALL_FAMILIES,
  KINDS,
  STALE_NOTE,
  abilities,
  addSelectedLabel,
  contextLabel,
  generatedLabel,
  kindCounts,
  kindWord,
  liveWord,
  modelCount,
  tierWord,
} from "../../services/sheet-words.ts";
import { type Mark, markOf } from "../../core/logos.ts";

export type { Mark, SheetModel, SheetProvider, SheetView };

/** Shown while the sheet is not read yet or still downloading (S-20.19). */
export const LOADING = "Loading the cloud model sheet…";

/** The Refresh button, and its words while a Refresh runs (the approved sketch). */
export const REFRESH = "Refresh";
export const REFRESHING = "Refreshing…";

/** The panel with no provider chosen (the owner's design). */
export const SELECT_TITLE = "Select a provider";
export const SELECT_TEXT = "Pick a provider on the left to see its models and add it.";
export const NOTHING_CHOSEN = { title: SELECT_TITLE, text: SELECT_TEXT } as const;

/** The connections in effect (`GET /admin/endpoints`), as the screen needs them. */
export interface Effect {
  /** The built-in providers and their formats (S-16.25). */
  readonly supported: Readonly<Record<string, string>>;
  readonly rows: readonly InEffect[];
}

/** The screen's own choices. */
export interface Choices {
  /** The kind chip (`null`: All). */
  readonly bucket: string | null;
  /** The chosen provider's sheet name. */
  readonly selected: string | null;
  /** The type box's kind (`null`, or one the provider lacks: its first). */
  readonly kind: string | null;
  /** The family box's family (`null`, or one not of the type: All families). */
  readonly family: string | null;
  /** The chosen provider's ticked models' ids. */
  readonly ticked: readonly string[];
  /** The models whose snapshots are open. */
  readonly open: readonly string[];
}

/** A kind chip. */
export interface ChipView {
  readonly kind: string | null;
  readonly label: string;
  readonly count: number;
  readonly on: boolean;
}

/** A provider's row. */
export interface ProviderRow {
  readonly name: string;
  readonly displayName: string;
  readonly mark: Mark;
  /** Its `tier`, for the chip's look, and the chip's words. */
  readonly tier: string;
  readonly tierWord: string;
  /** "<n> models", "1 model" or "no models". */
  readonly count: string;
  /** " · stale" after the count. */
  readonly stale: boolean;
  /** "No models yet". */
  readonly noModels: boolean;
  /** Listed but not offered (decision 451's other answer). */
  readonly greyed: boolean;
  readonly selected: boolean;
}

/** One model of the panel's list. */
export interface ModelRow {
  readonly id: string;
  /** Its `display_name`, or a snapshot's `variant`. */
  readonly label: string;
  /** A snapshot shown under its model. */
  readonly snapshot: boolean;
  readonly kind: string;
  readonly date: string | null;
  /** "<n>K ctx" or "<n>M ctx", or `""`. */
  readonly context: string;
  readonly abilities: readonly string[];
  /** "✓ Added" instead of a tick box. */
  readonly added: boolean;
  readonly ticked: boolean;
  /** The number of its snapshots ("+<n> snapshots"), 0 for none. */
  readonly snapshots: number;
  readonly open: boolean;
}

/** The chosen provider's panel. */
export interface PanelView {
  readonly name: string;
  readonly displayName: string;
  readonly mark: Mark;
  readonly tier: string;
  readonly tierWord: string;
  readonly count: string;
  readonly live: "live" | "stale";
  readonly staleNote: string | null;
  /** The type box. */
  readonly kinds: readonly { readonly kind: string; readonly label: string }[];
  readonly kind: string | null;
  /** The family box, after `allFamilies`. */
  readonly allFamilies: string;
  readonly families: readonly string[];
  readonly family: string | null;
  /** "＋ Add selected (<n> of <m>)". */
  readonly add: string;
  /** "✓ Key set": its connection in effect has its key. */
  readonly keySet: boolean;
  /** Its models shown, or `null` when it has none (no boxes either). */
  readonly rows: readonly ModelRow[] | null;
}

/** Everything the screen shows. */
export interface ProvidersView {
  readonly phase: SheetView["phase"];
  /** `LOADING` while the sheet is not read yet or still downloading. */
  readonly note: string | null;
  /** No sheet: the Gateway's message, shown with Refresh. */
  readonly message: string | null;
  readonly generated: string | null;
  readonly refresh: { readonly label: string; readonly enabled: boolean };
  readonly chips: readonly ChipView[];
  /** "<n> providers". */
  readonly head: string;
  readonly rows: readonly ProviderRow[];
  /** Shown in place of the rows when none fits the chip. */
  readonly empty: string | null;
  readonly panel: PanelView | null;
}

/** A provider listed (not hidden), with how. */
interface Listed {
  readonly provider: SheetProvider;
  readonly offer: Exclude<Offer, "hidden">;
}

/** The kinds `provider` has a model of. */
function kindsHad(provider: SheetProvider): string[] {
  return kindsOf(provider.models);
}

/** One model's row. */
function modelRow(model: SheetModel, label: string, snapshot: boolean, provider: string, effect: Effect, choices: Choices, snapshots: number): ModelRow {
  const added = isAdded(provider, model.id, effect.rows);
  return {
    id: model.id,
    label,
    snapshot,
    kind: kindWord(model.kind),
    date: model.releasedAt,
    context: contextLabel(model.context),
    abilities: abilities(model),
    added,
    ticked: !added && choices.ticked.includes(model.id),
    snapshots,
    open: snapshots > 0 && choices.open.includes(model.id),
  };
}

/** The panel of `provider`. */
function panelView(provider: SheetProvider, effect: Effect, choices: Choices): PanelView {
  const kinds = kindsHad(provider);
  const kind =
    choices.kind !== null && kinds.includes(choices.kind)
      ? choices.kind
      : choices.bucket !== null && kinds.includes(choices.bucket)
        ? choices.bucket
        : (kinds[0] ?? null);
  const families = familiesOf(visibleModels(provider.models, kind, null));
  const family = choices.family !== null && families.includes(choices.family) ? choices.family : null;
  const ticked = new Set(
    provider.models.filter((model) => choices.ticked.includes(model.id) && !isAdded(provider.name, model.id, effect.rows)).map((model) => model.id),
  );
  let rows: ModelRow[] | null = null;
  if (provider.models.length > 0) {
    rows = [];
    for (const group of groupSnapshots(visibleModels(provider.models, kind, family))) {
      const top = modelRow(group.model, group.model.displayName, false, provider.name, effect, choices, group.snapshots.length);
      rows.push(top);
      if (top.open) {
        rows.push(...group.snapshots.map((one) => modelRow(one, one.label, true, provider.name, effect, choices, 0)));
      }
    }
  }
  return {
    name: provider.name,
    displayName: provider.displayName,
    mark: markOf(provider.name, provider.displayName),
    tier: provider.tier,
    tierWord: tierWord(provider.tier),
    count: modelCount(provider.models.length),
    live: liveWord(provider.status),
    staleNote: liveWord(provider.status) === "stale" ? STALE_NOTE : null,
    kinds: kinds.map((one) => ({ kind: one, label: kindWord(one) })),
    kind,
    allFamilies: ALL_FAMILIES,
    families,
    family,
    add: addSelectedLabel(ticked.size, provider.models.length),
    keySet: keySet(provider.name, effect.rows),
    rows,
  };
}

/** What the screen shows for `sheet`, `effect` and `choices`. */
export function providersView(sheet: SheetView, effect: Effect, choices: Choices): ProvidersView {
  const refresh = {
    label: sheet.refreshing ? REFRESHING : REFRESH,
    enabled: !sheet.refreshing && (sheet.phase === "ready" || sheet.phase === "missing"),
  };
  const base = {
    phase: sheet.phase,
    note: sheet.phase === "unknown" || sheet.phase === "loading" ? LOADING : null,
    message: sheet.phase === "missing" ? sheet.message : null,
    generated: null,
    refresh,
    chips: [],
    head: "",
    rows: [],
    empty: null,
    panel: null,
  };
  if (sheet.phase !== "ready" || sheet.sheet === null) {
    return base;
  }
  const listed: Listed[] = sheet.sheet.providers.flatMap((provider) => {
    const offer = offerOf(provider, effect.supported);
    return offer === "hidden" ? [] : [{ provider, offer }];
  });
  const offered = listed.filter((one) => one.offer === "offered");
  const counts = kindCounts(offered.map((one) => kindsHad(one.provider)));
  const chips = KINDS.map((chip) => ({ kind: chip.kind, label: chip.label, count: counts[chip.kind ?? "all"] ?? 0, on: chip.kind === choices.bucket }));
  const bucket = choices.bucket;
  const shown = listed.filter((one) => bucket === null || kindsHad(one.provider).includes(bucket));
  const chosen = offered.find((one) => one.provider.name === choices.selected)?.provider;
  return {
    ...base,
    generated: generatedLabel(sheet.sheet.generatedAt),
    chips,
    head: shown.length === 1 ? "1 provider" : `${shown.length} providers`,
    rows: shown.map(({ provider, offer }) => ({
      name: provider.name,
      displayName: provider.displayName,
      mark: markOf(provider.name, provider.displayName),
      tier: provider.tier,
      tierWord: tierWord(provider.tier),
      count: modelCount(provider.models.length),
      stale: liveWord(provider.status) === "stale",
      noModels: provider.models.length === 0,
      greyed: offer === "greyed",
      selected: provider.name === chosen?.name,
    })),
    empty: shown.length === 0 ? `No providers serve ${chips.find((chip) => chip.on)?.label ?? "All"} yet.` : null,
    panel: chosen === undefined ? null : panelView(chosen, effect, choices),
  };
}
