// The Gateway section's words (S-20.25, S-20.28; the owner's approved sketch
// sketches/stop-button.html). Pure, so the unit tests read them without a page.

/** The list's heading. */
export const LIST_HEADING = "Settings";

/** Shown when the Gateway gave no settings to list. */
export const NO_SETTINGS = "The settings could not be read.";

/** The Stop box's heading and note. */
export const STOP_HEADING = "Stop";
export const STOP_NOTE = "Stops the Gateway. Workshop and other programs cannot reach it until it is started again.";

/** The button, and the question asked first (S-20.28's words). */
export const STOP_BUTTON = "Stop the Gateway";
export const QUESTION = "Stop the Gateway? Programs using it lose their models until it is started again.";
export const YES = "Stop";
export const NO = "Cancel";

/** What the page shows once the Gateway has stopped (S-20.28's words). */
export const STOPPED = "The Gateway has stopped. Start it again, then open Settings from its tray icon.";

/**
 * The names the owner approved in the sketch (sketches/stop-button.html) for
 * the settings it draws. The schema and the spec give no titles, so any
 * other setting shows its key alone.
 */
const NAMES: Readonly<Record<string, string>> = {
  "local.max_loaded_models": "Models loaded at once",
  "local.idle_unload_seconds": "Unload a model after this many idle seconds",
  "timeouts.first_token_seconds": "Longest wait for a reply to start (seconds)",
  "downloads.speed_limit_mbps": "Download speed limit (Mbit/s)",
  "server.bind": "Listen address",
  "hf.base_url": "Hugging Face address",
};

/** A setting's name and the key shown small beneath it (`null` when the key is the name). */
export function nameOf(key: string): { readonly name: string; readonly keyLine: string | null } {
  const name = NAMES[key];
  return name === undefined ? { name: key, keyLine: null } : { name, keyLine: key };
}
