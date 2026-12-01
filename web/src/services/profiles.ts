// The profiles, for the Profiles screen (S-20.22): the profiles in effect
// (`GET /admin/profiles`, C-7.1) with their models (`[[profile]]` of `GET
// /admin/config`, S-2.6), the staged list and the saved selection (`GET
// /admin/config-pending`'s `config` and `profile.active_profile`, S-2.8),
// the running profile (`profile` of `GET /admin/status`, C-7.2) and the
// local and speech models for the tick list (`[[local_model]]` and
// `[[stt_model]]` of the staged edit, else of the settings in effect). One store, asked every 5 seconds while
// the screen watches and the page is showing (S-20.5), and afresh after a
// staging, a switch, an Apply or a Revert. A bad or missing field never
// breaks it (decision 456). Also `POST /admin/switch-profile` (C-7.3).

import type { Answer } from "../core/bridge.ts";
import { forget, get, report, send, unreadable } from "../core/api.ts";
import { notify } from "../core/notices.ts";
import { every } from "../core/poll.ts";
import { type Stop, type Watchable, makeStore } from "../core/store.ts";
import type { ConfigAnswer, PendingConfig, PendingProfile, Profiles, StatusReport, SwitchAnswer } from "../types/api.ts";
import { at, filled, list, loose, objectOf, text } from "./fields.ts";

export type { Answer };

/** The routes (C-7.1 to C-7.3, S-2.6, S-2.8). */
export const PROFILES = "/admin/profiles";
export const STATUS = "/admin/status";
export const CONFIG = "/admin/config";
export const PENDING = "/admin/config-pending";
export const SWITCH = "/admin/switch-profile";

/** The routes the store reads. */
export type ProfilesRoute = typeof PROFILES | typeof STATUS | typeof CONFIG | typeof PENDING;

/** How often the profiles are asked for while showing. */
export const PROFILES_EVERY_MS = 5_000;

/** A `[[profile]]` entry: its name and its models, in order. */
export interface ProfileEntry {
  readonly name: string;
  readonly models: readonly string[];
}

/** A `[[local_model]]` entry, for the tick list: its name and its `source` (or `path`). */
export interface LocalModel {
  readonly name: string;
  readonly source: string;
}

/** A speech model's role (S-23.3): `interim` is the fast one, `final` the accurate one. */
export type SpeechRole = "interim" | "final";

/** A `[[stt_model]]` entry, for the tick list: its name, role and `source`. */
export interface SpeechModel {
  readonly name: string;
  readonly role: SpeechRole;
  readonly source: string;
}

/** What the screen shows. */
export interface ProfilesState {
  /** A first set of answers was read. */
  readonly known: boolean;
  /** The profiles in effect, in order, with their models. */
  readonly inEffect: readonly ProfileEntry[];
  /** The staged edit's profiles, or `null` when nothing is staged. */
  readonly staged: readonly ProfileEntry[] | null;
  /** The local models of the settings being edited (the staged edit's, else those in effect). */
  readonly localModels: readonly LocalModel[];
  /** The speech models of the same settings, those with a name and a known role. */
  readonly speechModels: readonly SpeechModel[];
  /** The running profile, or `null` for none. */
  readonly running: string | null;
  /** The saved selection (the next start's), or `null` for none. */
  readonly saved: string | null;
}

/** Before any answer. */
export const UNKNOWN: ProfilesState = { known: false, inEffect: [], staged: null, localModels: [], speechModels: [], running: null, saved: null };

/** The `[[profile]]` entries of a settings document, or `undefined` when it is not one. */
function readEntries(config: unknown): ProfileEntry[] | undefined {
  if (objectOf(config) === undefined) {
    return undefined;
  }
  return list(at(config, "profile")).flatMap((entry) => {
    const name = filled(at(entry, "name"));
    if (name === null) {
      return [];
    }
    const models = list(at(entry, "models")).filter((model) => typeof model === "string");
    return [{ name, models }];
  });
}

/** The `[[local_model]]` entries of a settings document, each with a name. */
function readLocalModels(config: unknown): LocalModel[] {
  return list(at(config, "local_model")).flatMap((entry) => {
    const name = filled(at(entry, "name"));
    if (name === null) {
      return [];
    }
    return [{ name, source: text(at(entry, "source"), text(at(entry, "path"), "")) }];
  });
}

/** The `[[stt_model]]` entries of a settings document with a name and the role `interim` or `final`. */
function readSpeechModels(config: unknown): SpeechModel[] {
  return list(at(config, "stt_model")).flatMap((entry) => {
    const name = filled(at(entry, "name"));
    const role = at(entry, "role");
    if (name === null || (role !== "interim" && role !== "final")) {
      return [];
    }
    return [{ name, role, source: text(at(entry, "source"), "") }];
  });
}

/** The four answers read into one state; `undefined` when one is not the answer expected. */
export function readState(answers: { profiles: unknown; config: unknown; pending: unknown; status: unknown }): ProfilesState | undefined {
  const names = loose<Profiles>(answers.profiles).profiles;
  const configAnswer = loose<ConfigAnswer>(answers.config);
  const live = readEntries(configAnswer.config);
  if (!Array.isArray(names) || live === undefined || objectOf(answers.pending) === undefined) {
    return undefined;
  }
  const pendingAnswer = loose<PendingConfig>(answers.pending);
  const pending = pendingAnswer.pending === true;
  const stagedConfig = pendingAnswer.config;
  const staged = pending ? (readEntries(stagedConfig) ?? null) : null;
  const edited = staged === null ? configAnswer.config : stagedConfig;
  const inEffect = names
    .filter((name) => typeof name === "string" && name !== "")
    .map((name: string) => ({ name, models: live.find((entry) => entry.name === name)?.models ?? [] }));
  return {
    known: true,
    inEffect,
    staged,
    localModels: readLocalModels(edited),
    speechModels: readSpeechModels(edited),
    running: filled(loose<StatusReport>(answers.status).profile),
    saved: filled(loose<PendingProfile>(pendingAnswer.profile).active_profile),
  };
}

/** What the store needs: the page's own, or a test's. */
export interface ProfilesDeps {
  /** `GET route`, read as S-20.6 says; its JSON, or `undefined`. */
  ask(route: ProfilesRoute): Promise<unknown>;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /** Shows S-20.6's notice for an answer that is not the one expected. */
  unreadable(): void;
}

/** The profiles' store. */
export interface ProfilesStore extends Watchable<ProfilesState> {
  /** Asks afresh now, and waits for the answers. */
  refresh(): Promise<void>;
}

/** A store on `deps`. */
export function profilesStore(deps: ProfilesDeps): ProfilesStore {
  let asked = 0;
  let used = 0;
  // Its timer runs only while the screen watches (OVERNIGHT-DECISIONS.md 3).
  const made = makeStore<ProfilesState>(UNKNOWN, () => deps.every(PROFILES_EVERY_MS, ask));
  async function ask(): Promise<void> {
    asked += 1;
    const mine = asked;
    const [profiles, config, pending, status] = await Promise.all([deps.ask(PROFILES), deps.ask(CONFIG), deps.ask(PENDING), deps.ask(STATUS)]);
    if (profiles === undefined || config === undefined || pending === undefined || status === undefined || mine < used) {
      return;
    }
    const state = readState({ profiles, config, pending, status });
    if (state === undefined) {
      deps.unreadable();
      return;
    }
    used = mine;
    made.set(state);
  }
  return { ...made.store, refresh: ask };
}

/** The page's store: every answer fresh, so a change shows at once. */
export const profiles: ProfilesStore = profilesStore({
  ask(route) {
    forget(route);
    return get(route);
  },
  every: (intervalMs, task) => every(intervalMs, task, PROFILES),
  unreadable: () => notify("error", unreadable(200)),
});

/** What a switch gave. */
export type SwitchOutcome = { readonly kind: "switched"; readonly restartRequired: boolean } | { readonly kind: "failed" };

/**
 * A switch's answer: `restart_required` of a 200; anything else is shown as
 * S-20.6 says by `show` (a refusal's message, 400 `switch_failed` or 404
 * `profile_not_found`, C-7.3), or by `odd` for a 200 that is not the answer
 * expected.
 */
export function readSwitch(answer: Answer | undefined, show: (answer: Answer | undefined) => unknown, odd: () => void): SwitchOutcome {
  const value = show(answer);
  if (answer?.status !== 200 || value === undefined) {
    return { kind: "failed" };
  }
  const restart = loose<SwitchAnswer>(value).restart_required;
  if (typeof restart !== "boolean") {
    odd();
    return { kind: "failed" };
  }
  return { kind: "switched", restartRequired: restart };
}

/** `POST /admin/switch-profile` with `{"name": name}` (C-7.3): nothing loads or unloads now (S-10.26). */
export async function switchProfile(name: string): Promise<SwitchOutcome> {
  const answer = await send("POST", SWITCH, JSON.stringify({ name }));
  return readSwitch(answer, report, () => notify("error", unreadable(200)));
}
