// The changes the Profiles screen makes to the `profile` list (S-20.22,
// S-2.5, decision 538), as plain values with no call and no page. A name is
// checked as the Gateway checks it (S-2.5), in the approved sketch's words.
// A profile keeps its model order and newly ticked models go last; models
// the tick list does not show (speech models, feature 32) stay where they
// are, and an entry's other keys are kept. A profile is found by its name,
// exactly (S-2.5); removing the last one sends `null`, which leaves the list
// out (S-2.7). The stager leaves every other setting as read, byte for byte.

import { at } from "../../services/fields.ts";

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
