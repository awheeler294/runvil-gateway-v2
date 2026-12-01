// Add a model, Remote's controller (S-20.19, S-20.20), apart from drawing:
// it watches the sheet and the connections in effect (services/), keeps
// the screen's own choices (the kind chip, the chosen provider, the type
// and family boxes, the ticks of each provider, the snapshots opened), and
// gives the drawing what to show. Refresh runs only when it can (one at a
// time, not while the sheet is still being read). It stages connecting
// and removing (S-20.20, 16.7): "＋ Add selected" opens the key box for a
// provider not connected (decision 452) or sends only the models; Connect
// sends the typed key, which the controller never keeps (it goes straight
// into the call's body, S-20.29); a refusal shows under the key box when it
// is open, else as a red notice (decision 455); a provider with no
// OpenAI-style address is refused at once in the panel (S-16.32, as the
// approved sketch draws it), except Anthropic and Google Gemini, connected
// in their own formats with no address sent (decisions 477, 627); Remove
// asks first. One staging at a time.
// Closing the screen stops every watch, so no timer is left running
// (OVERNIGHT-DECISIONS.md, entry 3).

import { makeCleanup } from "../../core/cleanup.ts";
import type { Watchable } from "../../core/store.ts";
import type { StageOutcome } from "../../services/endpoints.ts";
import { type ConnectBody, connectStep, isConnected } from "../../services/providers.ts";
import { type Choices, type Effect, type ProvidersView, type SheetView, providersView } from "./view.ts";

export type { ConnectBody, Effect, ProvidersView, SheetView, StageOutcome };

/** What the screen reads and does: the page's services, or a test's. */
export interface Sources {
  readonly sheet: Watchable<SheetView>;
  readonly endpoints: Watchable<Effect>;
  /**
   * The staged edit's connections (decision 452): `null` when nothing is
   * staged, `undefined` when that is not known yet (the review not read).
   */
  readonly staged: Watchable<readonly string[] | null | undefined>;
  /** Reads the staged edit's connections now (the review), when not known yet. */
  readStaged(): Promise<readonly string[] | null>;
  /** Downloads the sheet again (S-16.31). */
  refresh(): void;
  /** Stages connecting provider `id`, or adding models to it (S-16.27). */
  connect(id: string, body: ConnectBody): Promise<StageOutcome>;
  /** Stages removing connection `id` (S-16.28). */
  remove(id: string): Promise<StageOutcome>;
  /** Shows a red notice (decision 455). */
  notify(text: string): void;
}

/** What the drawing does with the key box after Connect: keep the typed key (a 412) or clear it. */
export type AfterConnect = "keep" | "clear";

/** The open screen. */
export interface Providers {
  /** Filters the list by a kind chip (`null`: All). */
  bucket(kind: string | null): void;
  /** Chooses the provider named `name`. */
  choose(name: string): void;
  /** Picks the type box's kind. */
  kind(kind: string): void;
  /** Picks the family box's family (`null`: All families). */
  family(family: string | null): void;
  /** Ticks or unticks the chosen provider's model `id`. */
  tick(id: string, on: boolean): void;
  /** Opens or closes the snapshots under model `id`. */
  snapshots(id: string): void;
  /** Refresh. */
  refresh(): void;
  /** "＋ Add selected": opens the key box, refuses at once, or stages the ticked models. */
  add(): Promise<void>;
  /** Connect with the typed `key`, which is not kept; says whether the box keeps it. */
  connect(key: string): Promise<AfterConnect>;
  /** Cancel: closes the key box. */
  cancel(): void;
  /** Remove: asks first. */
  askRemove(): void;
  /** Cancel on Remove's question. */
  cancelRemove(): void;
  /** Remove on the question: stages the removal. */
  remove(): Promise<void>;
  /** Closes the screen: every watch stops. */
  stop(): void;
}

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openProviders(sources: Sources, show: (view: ProvidersView) => void): Providers {
  let open = true;
  let bucket: string | null = null;
  let selected: string | null = null;
  let kind: string | null = null;
  let family: string | null = null;
  const ticks = new Map<string, Set<string>>();
  let opened = new Set<string>();
  let entering = false;
  let keyMessage: string | null = null;
  let message: string | null = null;
  let asking = false;
  let busy = false;
  let view: ProvidersView | undefined;
  const cleanup = makeCleanup();

  const update = (): void => {
    if (!open) {
      return;
    }
    const choices: Choices = {
      bucket,
      selected,
      kind,
      family,
      ticked: [...(selected === null ? [] : (ticks.get(selected) ?? []))],
      open: [...opened],
      staged: sources.staged.now() ?? null,
      entering,
      keyMessage,
      message,
      asking,
      busy,
    };
    view = providersView(sources.sheet.now(), sources.endpoints.now(), choices);
    show(view);
  };

  cleanup.watch(sources.sheet, update);
  cleanup.watch(sources.endpoints, update);
  cleanup.watch(sources.staged, update);

  /** Closes the key box, the panel's message and Remove's question. */
  const settle = (): void => {
    entering = false;
    keyMessage = null;
    message = null;
    asking = false;
  };

  /** The chosen provider of the sheet, and its ticks. */
  const chosen = () => {
    const provider = sources.sheet.now().sheet?.providers.find((one) => one.name === selected);
    return provider === undefined ? undefined : { provider, ticked: [...(ticks.get(provider.name) ?? [])] };
  };

  /**
   * Sends `run` as the one staging; `undefined` when another waits or the
   * screen closed. A call that throws counts as failed, so the staging ends
   * and the key box is still cleared.
   */
  async function alone(run: () => Promise<StageOutcome>): Promise<StageOutcome | undefined> {
    if (busy || !open) {
      return undefined;
    }
    busy = true;
    update();
    try {
      return await run();
    } catch {
      return { kind: "failed" };
    } finally {
      busy = false;
    }
  }

  /** Stages `body` for `id`; places what came back (decision 455). */
  async function stage(id: string, body: ConnectBody): Promise<StageOutcome | undefined> {
    const outcome = await alone(() => sources.connect(id, body));
    if (outcome === undefined) {
      return undefined;
    }
    if (selected === id) {
      keyMessage = null;
    }
    if (outcome.kind === "staged") {
      ticks.delete(id);
      if (selected === id) {
        settle();
      }
    } else if (outcome.kind !== "failed") {
      const words = outcome.kind === "stale" ? outcome.message : outcome.refusal.message;
      if (entering && selected === id) {
        keyMessage = words;
      } else {
        sources.notify(words);
      }
    }
    update();
    return outcome;
  }
  return {
    bucket(next) {
      bucket = next;
      update();
    },
    choose(name) {
      if (name !== selected) {
        settle();
        selected = name;
        kind = null;
        family = null;
        opened = new Set();
      }
      update();
    },
    kind(next) {
      kind = next;
      family = null;
      update();
    },
    family(next) {
      family = next;
      update();
    },
    tick(id, on) {
      if (selected === null) {
        return;
      }
      const own = ticks.get(selected) ?? new Set<string>();
      if (on) {
        own.add(id);
      } else {
        own.delete(id);
      }
      ticks.set(selected, own);
      update();
    },
    snapshots(id) {
      if (!opened.delete(id)) {
        opened.add(id);
      }
      update();
    },
    refresh() {
      if (open && view?.refresh.enabled === true) {
        sources.refresh();
      }
    },
    async add() {
      const now = chosen();
      if (now === undefined || busy) {
        return;
      }
      let staged = sources.staged.now();
      if (staged === undefined) {
        // Busy while the review is read, so a second click starts nothing.
        busy = true;
        update();
        try {
          staged = await sources.readStaged();
        } catch {
          staged = null;
        } finally {
          busy = false;
        }
        if (!open || chosen()?.provider.name !== now.provider.name) {
          update();
          return;
        }
      }
      const connected = isConnected(now.provider.name, sources.endpoints.now().rows, staged);
      const step = connectStep(now.provider, now.ticked, connected, null, sources.endpoints.now().supported);
      message = null;
      asking = false;
      if (step.kind === "refused") {
        message = step.message;
      } else if (step.kind === "ask-key") {
        entering = true;
        keyMessage = null;
      } else if (step.kind === "send") {
        await stage(step.id, step.body);
        return;
      }
      update();
    },
    async connect(key) {
      const now = chosen();
      if (now === undefined || !entering) {
        return "clear";
      }
      if (busy) {
        return "keep";
      }
      const step = connectStep(now.provider, now.ticked, false, key, sources.endpoints.now().supported);
      if (step.kind !== "send") {
        keyMessage = step.kind === "refused" ? step.message : keyMessage;
        update();
        return "clear";
      }
      const outcome = await stage(step.id, step.body);
      return outcome?.kind === "stale" ? "keep" : "clear";
    },
    cancel() {
      if (!busy) {
        entering = false;
        keyMessage = null;
        update();
      }
    },
    askRemove() {
      if (!busy) {
        settle();
        asking = true;
        update();
      }
    },
    cancelRemove() {
      asking = false;
      update();
    },
    async remove() {
      const id = selected;
      if (!asking || id === null) {
        return;
      }
      asking = false;
      const outcome = await alone(() => sources.remove(id));
      if (outcome?.kind === "stale") {
        sources.notify(outcome.message);
      } else if (outcome?.kind === "refused") {
        sources.notify(outcome.refusal.message);
      }
      update();
    },
    stop() {
      open = false;
      cleanup.run();
    },
  };
}
