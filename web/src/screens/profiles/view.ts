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
// Speech models (S-20.22, S-23.3), as the owner approved them
// (sketches/profiles-speech.html, decision 626): "speech" on a card, and
// under the local ones in the tick list each with its role in plain words
// and the file's word beside, with no order number; the tick rule's line.

import type { ProfileEntry, ProfilesState, SpeechRole } from "../../services/profiles.ts";
import type { SpeechHint } from "./edits.ts";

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
export const TICK_NOTE = "Online models can't be in a profile: they need no loading.";

/** After it, when the settings hold speech models (decision 626). */
export const SPEECH_NEXT_START = "Changes to speech models take effect the next time the Gateway starts.";

/** The speech part's heading in the tick list, and the line under it. */
export const SPEECH_GROUP = "Speech models, for dictation";
export const SPEECH_GROUP_NOTE =
  "At most one fast and one accurate one. An accurate one needs a fast one; a fast one alone does both jobs. The small grey word is the role's name in the settings file.";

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
  /** A `[[local_model]]` entry ("local"), a `[[stt_model]]` one ("speech"); else none. */
  readonly tag: "local" | "speech" | null;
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
  const speech = new Set(state.speechModels.map((model) => model.name));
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
      models: entry.models.map((name) => ({ name, tag: local.has(name) ? "local" : speech.has(name) ? "speech" : null })),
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

/** One speech model in the tick list. */
export interface SpeechTickView {
  readonly name: string;
  readonly source: string;
  readonly on: boolean;
  /** The settings file's word for its role, shown small beside. */
  readonly role: SpeechRole;
  /** "Fast:" or "Accurate:". */
  readonly label: string;
  readonly does: string;
  /** An accurate one while no fast one is ticked: greyed a little. */
  readonly dim: boolean;
  /** The row to untick first, outlined. */
  readonly first: boolean;
}

/** The New / Edit panel. */
export interface EditView {
  readonly title: string;
  /** The models are not read yet: the tick list says so and Save is greyed. */
  readonly reading: boolean;
  readonly error: string | null;
  readonly ticks: readonly TickView[];
  /** The speech models under them; none when the settings hold none (the part is then not drawn). */
  readonly speech: readonly SpeechTickView[];
  /** The line after a speech model's tick. */
  readonly hint: SpeechHint | null;
  /** The words under the tick list. */
  readonly tickNote: string;
  /** The amber warning for renaming the profile the Gateway starts with. */
  readonly warning: string | null;
  readonly canRemove: boolean;
  /** Remove's question while it is asked. */
  readonly question: string | null;
  /** Its warning for the profile the Gateway starts with. */
  readonly questionWarning: string | null;
}

/** The speech models in the tick list for `models`, with `first` outlined. */
function speechTicks(state: ProfilesState, models: readonly string[], first: string | null): SpeechTickView[] {
  const ticked = state.speechModels.filter((model) => models.includes(model.name));
  const hasFast = ticked.some((model) => model.role === "interim");
  const hasAccurate = ticked.some((model) => model.role === "final");
  return state.speechModels.map((model) => {
    const on = ticked.includes(model);
    const fast = model.role === "interim";
    return {
      name: model.name,
      source: model.source,
      on,
      role: model.role,
      label: fast ? "Fast:" : "Accurate:",
      does: !fast ? "corrects afterwards" : on && !hasAccurate ? "types while you speak, and corrects afterwards too" : "types while you speak",
      dim: !fast && !hasFast,
      first: model.name === first,
    };
  });
}

/** The panel for `draft`, with the line `hint` after a speech model's tick. */
export function editView(state: ProfilesState, draft: Draft, hint: SpeechHint | null = null): EditView {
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
    speech: speechTicks(state, draft.models, hint?.first ?? null),
    hint,
    tickNote: state.speechModels.length === 0 ? TICK_NOTE : `${TICK_NOTE} ${SPEECH_NEXT_START}`,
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
