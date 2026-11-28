// What the Profiles screen shows (S-20.22), as the owner's approved sketch
// sketches/profiles.html draws it (decision 538), as plain values with no
// call and no page. A card per profile: "Active" on the running one,
// "Starts next time" on the saved selection when it differs, each model by
// name (no count: old bug runvil-gateway#28), Activate and Edit. A staged
// edit is drawn on the cards ("New, not applied yet", "Changed, not
// applied yet", "Renamed, not applied yet" with "was <old>", "Removed when
// you apply"), and Activate is greyed on any card waiting for Apply (old
// bug #30). A rename is a staged profile in the place of one in effect
// whose name is gone, with the same models (PLAN-PROFILES.md decision 5);
// anything else shows as removed and new. The New / Edit panel:
// the tick list of local models numbered in the profile's order, the
// warnings for the profile the Gateway starts with, and Remove's question.

import type { ProfileEntry, ProfilesState } from "../../services/profiles.ts";

export type { ProfilesState };

/** The note under the heading (S-20.22). */
export const NOTE = "A profile is the set of models loaded when the Gateway starts. Models can still be loaded and unloaded while it runs.";

/** A card with no models (the sketch). */
export const NO_MODELS = "No models: nothing loads when the Gateway starts with this profile.";

/** Under Activate greyed on a profile not in effect (decision 538). */
export const APPLY_FIRST = "Apply first: the Gateway and Workshop don't know this profile yet, so it can't be activated.";

/** Under the running profile with a changed list. */
export const NEXT_START_LIST = "The new list is used from the next start after you apply.";

/** In the panel until the models have been read (Save greyed meanwhile). */
export const READING = "Still reading the models…";

/** Under the tick list (the sketch). */
export const TICK_NOTE = "Online models can't be in a profile: they need no loading. Speech models come with dictation (feature 32).";

/** What a card's profile is to the staged edit. */
export type CardKind = "live" | "new" | "changed" | "renamed" | "removed";

/** The words of a card waiting for Apply. */
const WAITING: Record<Exclude<CardKind, "live">, string> = {
  new: "New, not applied yet",
  changed: "Changed, not applied yet",
  renamed: "Renamed, not applied yet",
  removed: "Removed when you apply",
};

/** One model on a card. */
export interface ModelChip {
  readonly name: string;
  /** A `[[local_model]]` entry ("local"); else shown with no tag. */
  readonly local: boolean;
}

/** One card. */
export interface CardView {
  readonly name: string;
  readonly kind: CardKind;
  /** The name in effect of a renamed profile. */
  readonly was: string | null;
  /** The badge of a card waiting for Apply. */
  readonly waiting: string | null;
  readonly active: boolean;
  /** "Starts next time". */
  readonly next: boolean;
  /** Activate: shown, greyed, or not shown. */
  readonly activate: "on" | "greyed" | null;
  /** The name Activate switches to (the one in effect). */
  readonly target: string;
  /** Edit is shown. */
  readonly edit: boolean;
  readonly hint: string | null;
  readonly models: readonly ModelChip[];
  /** The words for a card with no models, or `null`. */
  readonly noModels: string | null;
}

/** One card's profile and what it is to the staged edit. */
interface Placed {
  readonly entry: ProfileEntry;
  readonly kind: CardKind;
  readonly was: string | null;
}

/** Whether two profiles name the same models in the same order. */
function sameModels(one: ProfileEntry, other: ProfileEntry): boolean {
  return JSON.stringify(one.models) === JSON.stringify(other.models);
}

/** The staged list (or the list in effect) placed against the list in effect, removed ones last. */
function placed(state: ProfilesState): Placed[] {
  const live = state.inEffect;
  const staged = state.staged;
  if (staged === null) {
    return live.map((entry) => ({ entry, kind: "live", was: null }));
  }
  const stagedNames = new Set(staged.map((entry) => entry.name));
  const renamedFrom = new Set<string>();
  const shown: Placed[] = staged.map((entry, index) => {
    const same = live.find((one) => one.name === entry.name);
    if (same !== undefined) {
      return { entry, kind: sameModels(same, entry) ? "live" : "changed", was: null };
    }
    const there = live[index];
    if (there !== undefined && !stagedNames.has(there.name) && sameModels(there, entry)) {
      renamedFrom.add(there.name);
      return { entry, kind: "renamed", was: there.name };
    }
    return { entry, kind: "new", was: null };
  });
  const removed: Placed[] = live
    .filter((entry) => !stagedNames.has(entry.name) && !renamedFrom.has(entry.name))
    .map((entry) => ({ entry, kind: "removed", was: null }));
  return [...shown, ...removed];
}

/** The cards, in the order of the staged list (or the list in effect), removed ones last. */
export function cards(state: ProfilesState): CardView[] {
  const local = new Set(state.localModels.map((model) => model.name));
  return placed(state).map(({ entry, kind, was }) => {
    const inEffect = kind === "new" ? null : (was ?? entry.name);
    const active = inEffect !== null && inEffect === state.running;
    const next = inEffect !== null && inEffect === state.saved && state.saved !== state.running;
    const hidden = (active && state.saved === state.running) || next;
    let hint: string | null = null;
    if (kind === "new" || kind === "renamed") {
      hint = APPLY_FIRST;
    } else if (kind === "changed" && active) {
      hint = NEXT_START_LIST;
    }
    return {
      name: entry.name,
      kind,
      was,
      waiting: kind === "live" ? null : WAITING[kind],
      active,
      next,
      activate: hidden ? null : kind === "live" ? "on" : "greyed",
      target: inEffect ?? entry.name,
      edit: kind !== "removed",
      hint,
      models: entry.models.map((name) => ({ name, local: local.has(name) })),
      noModels: entry.models.length === 0 ? NO_MODELS : null,
    };
  });
}

/** The red notice when the saved selection names no profile in effect (PLAN-PROFILES.md decision 3). */
export function danglingWarning(state: ProfilesState): string | null {
  const saved = state.saved;
  if (!state.known || saved === null || state.inEffect.some((entry) => entry.name === saved)) {
    return null;
  }
  return `The Gateway will start with no profile next time: there is no profile called "${saved}" any more. Activate one to choose.`;
}

/** The open panel's state. */
export interface Draft {
  /** The profile edited, by the name shown (`null`: a new one). */
  readonly orig: string | null;
  /** Its name in effect (`null`: not in effect yet). */
  readonly live: string | null;
  readonly name: string;
  /** Its models in order, those the tick list does not show included. */
  readonly models: readonly string[];
  readonly error: string | null;
  /** Remove's question is asked. */
  readonly asking: boolean;
}

/** One local model in the tick list. */
export interface TickView {
  readonly name: string;
  readonly source: string;
  /** Its place among the ticked models shown (from 1), or `null`. */
  readonly order: number | null;
}

/** The New / Edit panel. */
export interface EditView {
  readonly title: string;
  /** The models are not read yet: the tick list says so and Save is greyed. */
  readonly reading: boolean;
  readonly error: string | null;
  readonly ticks: readonly TickView[];
  /** The amber warning for renaming the profile the Gateway starts with. */
  readonly warning: string | null;
  readonly canRemove: boolean;
  /** Remove's question while it is asked. */
  readonly question: string | null;
  /** Its warning for the profile the Gateway starts with. */
  readonly questionWarning: string | null;
}

/** The panel for `draft`. */
export function editView(state: ProfilesState, draft: Draft): EditView {
  const shownTicked = draft.models.filter((model) => state.localModels.some((local) => local.name === model));
  const startsWith = draft.live !== null && draft.live === state.saved;
  const typed = draft.name.trim() === "" ? "…" : draft.name.trim();
  return {
    title: draft.orig === null ? "New profile" : `Edit "${draft.orig}"`,
    reading: !state.known,
    error: draft.error,
    ticks: state.localModels.map((model) => {
      const at = shownTicked.indexOf(model.name);
      return { name: model.name, source: model.source, order: at === -1 ? null : at + 1 };
    }),
    warning:
      startsWith && draft.name !== draft.live
        ? `This is the profile the Gateway starts with. After you apply the new name, the next start finds no profile called "${draft.live ?? ""}" and starts with no profile, unless you activate "${typed}" after applying.`
        : null,
    canRemove: draft.orig !== null,
    question: draft.asking && draft.orig !== null ? `Remove the profile "${draft.orig}"? It waits in the orange bar until you apply.` : null,
    questionWarning:
      draft.asking && startsWith ? "It is the profile the Gateway starts with: after you apply, the next start loads no profile unless you activate another one." : null,
  };
}
