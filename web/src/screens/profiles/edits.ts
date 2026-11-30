// The changes the Profiles screen makes to the `profile` list (S-20.22,
// S-2.5, decision 538), as plain values with no call and no page. A name is
// checked as the Gateway checks it (S-2.5), in the approved sketch's words.
// A profile keeps its model order and newly ticked models go last; models
// the tick list does not show stay where they are, and an entry's other
// keys are kept. A speech model's tick follows S-23.3's rule, so the panel
// never holds a list the Gateway would refuse (old bug runvil-gateway#29),
// as the owner approved it (sketches/profiles-speech.html, decision 626). A profile is found by its name,
// exactly (S-2.5); removing the last one sends `null`, which leaves the list
// out (S-2.7). The stager leaves every other setting as read, byte for byte.

import { at } from "../../services/fields.ts";
import type { SpeechModel } from "../../services/profiles.ts";

/** Where the profiles are in the settings document. */
export const PROFILE_LIST = ["profile"] as const;

/** One change to the list. */
export type ProfileEdit =
  | { readonly kind: "add"; readonly name: string; readonly models: readonly string[] }
  | { readonly kind: "change"; readonly from: string; readonly name: string; readonly models: readonly string[] }
  | { readonly kind: "remove"; readonly name: string };

/** What is wrong with `name` among the other profiles' names `taken`, in the sketch's words; `null` when nothing. */
export function nameProblem(name: string, taken: readonly string[]): string | null {
  if (name === "") {
    return "Give the profile a name.";
  }
  if (name.trim() !== name) {
    return "The name can't start or end with a space.";
  }
  if (name === "." || name === "..") {
    return 'The name can\'t be "." or "..".';
  }
  if (name.includes("/") || name.includes("\\")) {
    return "The name can't hold / or \\.";
  }
  if (taken.includes(name)) {
    return `There is already a profile called "${name}".`;
  }
  return null;
}

/** `models` with `model` ticked (at the end, when it was not) or unticked. */
export function ticked(models: readonly string[], model: string, on: boolean): string[] {
  if (on) {
    return models.includes(model) ? [...models] : [...models, model];
  }
  return models.filter((one) => one !== model);
}

/** The line under the tick list after a speech model's tick: `stop` when the click was not taken, `info` when it moved a tick. */
export interface SpeechHint {
  readonly kind: "stop" | "info";
  readonly text: string;
  /** The speech model to untick first, outlined. */
  readonly first: string | null;
}

/**
 * `models` after the speech model `model` (one of `speech`) is ticked or
 * unticked (S-23.3: at most one interim, the fast one, and one final, the
 * accurate one; a final one needs an interim one). An accurate one with no
 * fast one, or unticking the fast one while an accurate one is ticked, is
 * not taken; a second one of a role takes the other one's place.
 */
export function tickedSpeech(
  models: readonly string[],
  speech: readonly SpeechModel[],
  model: string,
  on: boolean,
): { readonly models: string[]; readonly hint: SpeechHint | null } {
  const role = speech.find((one) => one.name === model)?.role;
  const of = (wanted: string): string[] => models.filter((one) => speech.some((known) => known.name === one && known.role === wanted));
  const fast = of("interim");
  const accurate = of("final");
  if (on) {
    if (role === "final" && fast.length === 0) {
      const text = `Tick a fast speech model first. ${model} is an accurate one: it only corrects what a fast one has typed, so a profile can't have it on its own.`;
      return { models: [...models], hint: { kind: "stop", text, first: null } };
    }
    const other = (role === "interim" ? fast : accurate)[0];
    if (other !== undefined && other !== model) {
      const text = `A profile has only one ${role === "interim" ? "fast" : "accurate"} speech model, so ${model} takes the place of ${other}.`;
      return { models: models.map((one) => (one === other ? model : one)), hint: { kind: "info", text, first: null } };
    }
    return { models: ticked(models, model, true), hint: null };
  }
  const first = accurate[0];
  if (role === "interim" && first !== undefined) {
    const another = speech.some((one) => one.role === "interim" && one.name !== model);
    const text = `Untick ${first} first. It is the accurate one, and a profile can't have an accurate speech model without a fast one.${another ? " To change the fast one instead, just tick the other fast one." : ""}`;
    return { models: [...models], hint: { kind: "stop", text, first } };
  }
  return { models: ticked(models, model, false), hint: null };
}

/** A change of the `profile` value as read, and whether the profile it names was missing. */
export interface ListChange {
  /** The new list (`null`: none left), or `undefined` when nothing changes. */
  change(current: unknown): unknown;
  /** Whether the last `change` found no profile with the name it changes or removes. */
  missing(): boolean;
}

/** `edit` as a change of the `profile` list. */
export function profileChange(edit: ProfileEdit): ListChange {
  let missing = false;
  return {
    change(current) {
      missing = false;
      const entries: unknown[] = Array.isArray(current) ? current : [];
      if (edit.kind === "add") {
        return [...entries, { name: edit.name, models: [...edit.models] }];
      }
      const name = edit.kind === "change" ? edit.from : edit.name;
      const place = entries.findIndex((entry) => at(entry, "name") === name);
      const found = entries[place];
      if (place === -1 || found === null || typeof found !== "object") {
        missing = true;
        return undefined;
      }
      if (edit.kind === "remove") {
        const left = entries.filter((_, index) => index !== place);
        return left.length === 0 ? null : left;
      }
      const next = { ...(found as Record<string, unknown>), name: edit.name, models: [...edit.models] };
      if (JSON.stringify(next) === JSON.stringify(found)) {
        return undefined;
      }
      return entries.map((entry, index) => (index === place ? next : entry));
    },
    missing: () => missing,
  };
}
