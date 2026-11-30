// The Profiles screen's controller (S-20.22, S-20.21, S-20.6, C-7.3,
// decision 538), apart from drawing: it watches the profiles, opens the
// New / Edit panel, checks the name, stages each change of the `profile`
// list (one at a time), asks before Remove, sends Activate and sets or
// clears the restart notice. A refusal shows its message and each of its
// problems' messages as red notices (as Model folders, decision 526); a 412,
// or a profile gone meanwhile, S-20.21's words, with the panel kept as
// typed. When the saved selection names no profile in effect it says so
// once (PLAN-PROFILES.md decision 3). Closing the screen stops every watch.

import type { Stop, Watchable } from "../../core/store.ts";
import type { ProfilesState, SwitchOutcome } from "../../services/profiles.ts";
import { RESTART_NOTICE } from "../../services/review.ts";
import type { SettingsOutcome } from "../../services/stage-settings.ts";
import { STALE } from "../../services/stage-settings.ts";
import { type ProfileEdit, type SpeechHint, nameProblem, ticked, tickedSpeech } from "./edits.ts";
import { type CardView, type Draft, type EditView, cards, danglingWarning, editView } from "./view.ts";

export type { ProfileEdit, ProfilesState, SettingsOutcome };

/** S-20.21's words after a 412. */
export const STALE_WORDS = STALE;

/** What the screen reads and does: the page's services, or a test's. */
export interface Sources {
  readonly profiles: Watchable<ProfilesState>;
  /** Asks the profiles afresh. */
  refresh(): Promise<void>;
  /** Stages `edit` on the whole settings (S-20.21); `missing`: the profile it names was gone. */
  stage(edit: ProfileEdit): Promise<{ readonly outcome: SettingsOutcome; readonly missing: boolean }>;
  /** `POST /admin/switch-profile` (C-7.3); a refusal is shown by it. */
  switchTo(name: string): Promise<SwitchOutcome>;
  /** Whether an Apply needing a restart was made since the page opened. */
  applyNeedsRestart(): boolean;
  /** Shows the restart notice with `text`, or takes it away (`null`). */
  restart(text: string | null): void;
  /** Shows a red notice (S-20.6). */
  notify(text: string): void;
}

/** The open panel, as drawn. */
export interface PanelView extends EditView {
  /** A new number each time a panel opens, so the typed name is set only then. */
  readonly key: number;
  readonly name: string;
}

/** What the screen shows. */
export interface ProfilesView {
  readonly known: boolean;
  readonly cards: readonly CardView[];
  readonly edit: PanelView | null;
  /** A change waits for its answer: every button is greyed. */
  readonly busy: boolean;
}

/** The open screen. */
export interface Profiles {
  newProfile(): void;
  /** Edit on the card named `name`. */
  edit(name: string): void;
  cancel(): void;
  typeName(text: string): void;
  tick(model: string, on: boolean): void;
  save(): Promise<void>;
  askRemove(): void;
  cancelRemove(): void;
  remove(): Promise<void>;
  /** Activate, switching to `name` (the profile in effect). */
  activate(name: string): Promise<void>;
  stop(): void;
}

/**
 * The restart notice after a switch to `name` (S-20.21, S-20.22): its words
 * when a restart is needed; else none, unless an Apply still needs a
 * restart (PLAN-PROFILES.md decision 4).
 */
export function restartAfterSwitch(name: string, restartRequired: boolean, applyNeedsRestart: boolean): string | null {
  if (restartRequired) {
    return `Restart the Gateway to start profile ${name}.`;
  }
  return applyNeedsRestart ? RESTART_NOTICE : null;
}

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openProfiles(sources: Sources, show: (view: ProfilesView) => void): Profiles {
  let open = true;
  let busy = false;
  let draft: Draft | null = null;
  /** The line after a speech model's tick, while the panel is open. */
  let hint: SpeechHint | null = null;
  let key = 0;
  let warned: string | null = null;

  const update = (): void => {
    if (!open) {
      return;
    }
    const state = sources.profiles.now();
    show({
      known: state.known,
      cards: cards(state),
      edit: draft === null ? null : { ...editView(state, draft, hint), key, name: draft.name },
      busy,
    });
  };

  const stops: Stop[] = [
    sources.profiles.watch((state) => {
      const warning = danglingWarning(state);
      if (warning !== null && warning !== warned) {
        sources.notify(warning);
      }
      warned = warning;
      update();
    }),
  ];

  const opened = (next: Draft): void => {
    key += 1;
    draft = next;
    hint = null;
    update();
  };

  /** Stages `edit` unless another change waits; closes the panel once staged. */
  async function stage(edit: ProfileEdit): Promise<void> {
    if (busy) {
      return;
    }
    busy = true;
    update();
    let done: { outcome: SettingsOutcome; missing: boolean };
    try {
      done = await sources.stage(edit);
    } finally {
      busy = false;
      update();
    }
    const { outcome } = done;
    if (outcome.kind === "refused") {
      sources.notify(outcome.refusal.message);
      for (const problem of outcome.refusal.problems) {
        if (problem.message !== "" && problem.message !== outcome.refusal.message) {
          sources.notify(problem.message);
        }
      }
    } else if (outcome.kind === "stale") {
      sources.notify(outcome.message);
    } else if (done.missing) {
      sources.notify(STALE_WORDS);
    } else if (outcome.kind === "staged" || outcome.kind === "unchanged") {
      draft = null;
      void sources.refresh();
    }
    update();
  }

  return {
    newProfile() {
      if (draft === null) {
        opened({ orig: null, live: null, name: "", models: [], error: null, asking: false });
      }
    },
    edit(name) {
      const card = cards(sources.profiles.now()).find((one) => one.name === name && one.edit);
      if (card === undefined || draft !== null) {
        return;
      }
      const live = card.kind === "new" ? null : (card.was ?? card.name);
      opened({ orig: card.name, live, name: card.name, models: card.models.map((model) => model.name), error: null, asking: false });
    },
    cancel() {
      draft = null;
      update();
    },
    typeName(text) {
      if (draft !== null) {
        draft = { ...draft, name: text, error: null };
        update();
      }
    },
    tick(model, on) {
      if (draft === null) {
        return;
      }
      // A speech model follows S-23.3's rule (decision 626); any other tick takes the line away.
      const speech = sources.profiles.now().speechModels;
      const done = speech.some((one) => one.name === model) ? tickedSpeech(draft.models, speech, model, on) : { models: ticked(draft.models, model, on), hint: null };
      draft = { ...draft, models: done.models };
      hint = done.hint;
      update();
    },
    async save() {
      // Never staged before the models are read: a failed read must not stage a profile with none.
      if (draft === null || !sources.profiles.now().known) {
        return;
      }
      const orig = draft.orig;
      const taken = cards(sources.profiles.now())
        .filter((card) => card.kind !== "removed" && card.name !== orig)
        .map((card) => card.name);
      const problem = nameProblem(draft.name, taken);
      if (problem !== null) {
        draft = { ...draft, error: problem };
        update();
        return;
      }
      const { name, models } = draft;
      await stage(orig === null ? { kind: "add", name, models } : { kind: "change", from: orig, name, models });
    },
    askRemove() {
      if (draft !== null && draft.orig !== null) {
        draft = { ...draft, asking: true };
        update();
      }
    },
    cancelRemove() {
      if (draft !== null) {
        draft = { ...draft, asking: false };
        update();
      }
    },
    async remove() {
      if (draft?.orig === null || draft?.orig === undefined || !draft.asking) {
        return;
      }
      await stage({ kind: "remove", name: draft.orig });
    },
    async activate(name) {
      if (busy) {
        return;
      }
      busy = true;
      update();
      let outcome: SwitchOutcome;
      try {
        outcome = await sources.switchTo(name);
      } finally {
        busy = false;
        update();
      }
      if (outcome.kind === "switched") {
        sources.restart(restartAfterSwitch(name, outcome.restartRequired, sources.applyNeedsRestart()));
      }
      await sources.refresh();
      update();
    },
    stop() {
      open = false;
      for (const stop of stops.splice(0)) {
        stop();
      }
    },
  };
}
