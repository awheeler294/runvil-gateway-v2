// The Remote page's controller (S-20.14), apart from drawing: it watches
// the online models and the connections in effect (services/, each asked
// every 5 seconds while showing and again after an Apply or a Revert,
// decision 454), keeps the screen's own choices (the kind filter and the
// chosen model or connection), and gives the drawing what to show. Remove
// on a connection asks first in the panel, then stages the removal
// (S-20.20, S-20.26, S-16.28); a refusal or a 412 shows as a red notice
// (decision 455). One removal at a time.
// Closing the screen stops every watch, so no timer is left running
// (OVERNIGHT-DECISIONS.md, entry 3).

import { makeCleanup } from "../../core/cleanup.ts";
import type { Watchable } from "../../core/store.ts";
import type { Endpoints, StageOutcome } from "../../services/endpoints.ts";
import type { Online } from "../../services/online.ts";
import { type RemoteView, type Selection, remoteView } from "./view.ts";

export type { Endpoints, Online, RemoteView, StageOutcome };

/** What the screen reads: the page's services, or a test's. */
export interface Sources {
  readonly online: Watchable<Online>;
  readonly endpoints: Watchable<Endpoints>;
  /** The staged edit's connections (`null`: nothing staged; `undefined`: not known yet). */
  readonly staged: Watchable<readonly string[] | null | undefined>;
  /** Stages removing connection `id` (S-16.28). */
  remove(id: string): Promise<StageOutcome>;
  /** Shows a red notice (decision 455). */
  notify(text: string): void;
}

/** The open screen. */
export interface Remote {
  /** Filters the list by a kind chip (`null`: All). */
  filter(kind: string | null): void;
  /** Chooses the model named `name`, as listed under `connection` (`null`: after the connections). */
  chooseModel(connection: string | null, name: string): void;
  /** Chooses the connection `id`. */
  chooseConnection(id: string): void;
  /** Remove on the chosen connection: asks first. */
  askRemove(): void;
  /** Cancel on Remove's question. */
  cancelRemove(): void;
  /** Remove on the question: stages the removal. */
  remove(): Promise<void>;
  /** Closes the screen: every watch stops. */
  stop(): void;
}

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openRemote(sources: Sources, show: (view: RemoteView) => void): Remote {
  let open = true;
  let filter: string | null = null;
  let selection: Selection = null;
  let asking = false;
  let busy = false;
  const cleanup = makeCleanup();

  const update = (): void => {
    if (open) {
      show(remoteView(sources.online.now(), sources.endpoints.now(), { filter, selection, asking, busy, staged: sources.staged.now() ?? null }));
    }
  };

  cleanup.watch(sources.online, update);
  cleanup.watch(sources.endpoints, update);
  cleanup.watch(sources.staged, update);

  /** Whether the chosen connection can be removed now (not already being removed). */
  const removable = (id: string): boolean => {
    const panel = remoteView(sources.online.now(), sources.endpoints.now(), { filter, selection, staged: sources.staged.now() ?? null }).panel;
    return panel?.kind === "connection" && panel.id === id && panel.remove;
  };
  return {
    filter(kind) {
      filter = kind;
      update();
    },
    chooseModel(connection, name) {
      asking = false;
      selection = { kind: "model", connection, name };
      update();
    },
    chooseConnection(id) {
      asking = false;
      selection = { kind: "connection", id };
      update();
    },
    askRemove() {
      if (selection?.kind === "connection" && !busy && removable(selection.id)) {
        asking = true;
        update();
      }
    },
    cancelRemove() {
      asking = false;
      update();
    },
    async remove() {
      if (!asking || busy || selection?.kind !== "connection") {
        return;
      }
      const id = selection.id;
      asking = false;
      if (!removable(id)) {
        update();
        return;
      }
      busy = true;
      update();
      let outcome: StageOutcome;
      try {
        outcome = await sources.remove(id);
      } finally {
        busy = false;
      }
      if (outcome.kind === "stale") {
        sources.notify(outcome.message);
      } else if (outcome.kind === "refused") {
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
