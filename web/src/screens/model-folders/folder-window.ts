// The folder window's logic (S-20.41, S-19.21 to S-19.23; the approved
// sketches' "Choose a folder"), apart from drawing. It opens at the home
// folder (an empty path, where the route starts; decision 527). "← Up"
// goes to the folder above; at the top (no folder above) it shows "This
// PC": the last answer's suggestions as the places to start from, where
// "Use this folder" is greyed. A subfolder or a place goes in. "Show hidden
// folders" asks the folder again. A refusal, and every other failure, shows
// its words inside the window, which stays on the folder shown before
// (decision 528; a red notice would be hidden behind the window). Only the
// newest answer counts. "Use this folder" stages the folder as typing does
// and closes the window once answered, whatever the answer (a refusal
// shows as red notices on the card); Cancel closes it.

import type { Browsed, Listing } from "../../services/folder-browser.ts";
import { insideOf } from "../../services/folder-browser.ts";

export type { Browsed, Listing };

/** Where "← Up" leads at the top (decision 527). */
export const THIS_PC = "This PC";

/** A folder with no subfolders (the approved sketch). */
export const NO_FOLDERS = "No folders here";

/** What the window shows. */
export interface WindowView {
  /** The folder shown, "This PC", or `""` before a first answer. */
  readonly where: string;
  /** Whether "← Up" shows. */
  readonly up: boolean;
  /** The subfolders' names, or at "This PC" the places' paths. */
  readonly folders: readonly string[];
  /** Whether to say "No folders here". */
  readonly empty: boolean;
  /** "Show hidden folders". */
  readonly hidden: boolean;
  /** Whether "Use this folder" may be clicked. */
  readonly canUse: boolean;
  /** A failure's words, shown inside the window. */
  readonly message: string | null;
  /** A folder is being asked. */
  readonly busy: boolean;
}

/** What the window reads and does: the page's, or a test's. */
export interface WindowSources {
  /** Asks a folder (`""`: the home folder). */
  browse(path: string, hidden: boolean): Promise<Browsed>;
  /** Stages the folder, as typing it does. */
  stage(path: string): Promise<unknown>;
  /** The window closed. */
  closed(): void;
}

/** The open window's controls. */
export interface FolderWindow {
  up(): void;
  /** The subfolder, or the place, at `index`. */
  open(index: number): void;
  showHidden(on: boolean): void;
  choose(): Promise<void>;
  cancel(): void;
}

/** Where the window is. */
type Place = { readonly kind: "start" } | { readonly kind: "folder"; readonly listing: Listing } | { readonly kind: "places"; readonly places: readonly string[] };

/** Opens the window on `sources`; `show` is told what to show at each change. */
export function openFolderWindow(sources: WindowSources, show: (view: WindowView) => void): FolderWindow {
  let place: Place = { kind: "start" };
  let hidden = false;
  let message: string | null = null;
  /** The ask whose answer counts, and the "Show hidden folders" it asks with. */
  let asking: { readonly id: number; readonly hidden: boolean } | null = null;
  let asked = 0;
  let using = false;
  let closed = false;

  const update = (): void => {
    if (closed) {
      return;
    }
    const folders = place.kind === "folder" ? place.listing.entries.map((entry) => entry.name) : place.kind === "places" ? place.places : [];
    show({
      where: place.kind === "folder" ? place.listing.current : place.kind === "places" ? THIS_PC : "",
      up: place.kind === "folder",
      folders,
      empty: place.kind === "folder" && folders.length === 0,
      hidden: asking?.hidden ?? hidden,
      canUse: place.kind === "folder" && asking === null && !using,
      message,
      busy: asking !== null,
    });
  };

  async function ask(path: string, withHidden: boolean): Promise<void> {
    asked += 1;
    const mine = { id: asked, hidden: withHidden };
    asking = mine;
    update();
    const browsed = await sources.browse(path, withHidden);
    if (closed || asking !== mine) {
      return;
    }
    asking = null;
    if (browsed.kind === "listed") {
      place = { kind: "folder", listing: browsed.listing };
      hidden = withHidden;
      message = null;
    } else if (browsed.kind === "failed") {
      message = browsed.words;
    }
    update();
  }

  function close(): void {
    if (!closed) {
      closed = true;
      sources.closed();
    }
  }

  void ask("", false);

  return {
    up() {
      if (place.kind !== "folder") {
        return;
      }
      if (place.listing.parent !== null) {
        void ask(place.listing.parent, hidden);
        return;
      }
      asking = null;
      place = { kind: "places", places: place.listing.suggestions };
      message = null;
      update();
    },
    open(index) {
      if (place.kind === "folder") {
        const entry = place.listing.entries[index];
        if (entry !== undefined) {
          void ask(insideOf(place.listing.current, entry.name), hidden);
        }
      } else if (place.kind === "places") {
        const found = place.places[index];
        if (found !== undefined) {
          void ask(found, hidden);
        }
      }
    },
    showHidden(on) {
      if (place.kind === "folder") {
        void ask(place.listing.current, on);
      } else {
        hidden = on;
        update();
      }
    },
    async choose() {
      if (place.kind !== "folder" || asking !== null || using || closed) {
        return;
      }
      using = true;
      update();
      try {
        await sources.stage(place.listing.current);
      } finally {
        using = false;
        close();
      }
    },
    cancel: close,
  };
}
