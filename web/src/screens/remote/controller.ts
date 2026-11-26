// The Remote page's controller (S-20.14), apart from drawing: it watches
// the online models and the connections in effect (services/, each asked
// every 5 seconds while showing and again after an Apply or a Revert,
// decision 454), keeps the screen's own choices (the kind filter and the
// chosen model or connection), and gives the drawing what to show.
// Closing the screen stops every watch, so no timer is left running
// (OVERNIGHT-DECISIONS.md, entry 3).

import type { Stop, Watchable } from "../../core/store.ts";
import type { Endpoints } from "../../services/endpoints.ts";
import type { Online } from "../../services/online.ts";
import { type RemoteView, type Selection, remoteView } from "./view.ts";

export type { Endpoints, Online, RemoteView };

/** What the screen reads: the page's services, or a test's. */
export interface Sources {
  readonly online: Watchable<Online>;
  readonly endpoints: Watchable<Endpoints>;
}

/** The open screen. */
export interface Remote {
  /** Filters the list by a kind chip (`null`: All). */
  filter(kind: string | null): void;
  /** Chooses the model named `name`, as listed under `connection` (`null`: after the connections). */
  chooseModel(connection: string | null, name: string): void;
  /** Chooses the connection `id`. */
  chooseConnection(id: string): void;
  /** Closes the screen: every watch stops. */
  stop(): void;
}

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openRemote(sources: Sources, show: (view: RemoteView) => void): Remote {
  let open = true;
  let filter: string | null = null;
  let selection: Selection = null;
  const stops: Stop[] = [];

  const update = (): void => {
    if (open) {
      show(remoteView(sources.online.now(), sources.endpoints.now(), { filter, selection }));
    }
  };

  stops.push(sources.online.watch(update), sources.endpoints.watch(update));
  return {
    filter(kind) {
      filter = kind;
      update();
    },
    chooseModel(connection, name) {
      selection = { kind: "model", connection, name };
      update();
    },
    chooseConnection(id) {
      selection = { kind: "connection", id };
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
