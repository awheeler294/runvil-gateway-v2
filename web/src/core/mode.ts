// How the page was opened (S-20.2, S-20.4): in a browser, or in Workshop's
// panel with `?mode=panel&bridge=<Workshop's origin>`.

import type { Mode } from "./registry.ts";

/** The mode, and in Workshop's panel the bridge's origin if it is good. */
export interface Opened {
  readonly mode: Mode;
  /** Workshop's origin; `null` in a browser or when it is not good. */
  readonly bridge: string | null;
}

/** Whether `host` (as a URL gives it) is this computer: `localhost`, an
 * address in 127.0.0.0/8 or `[::1]`. */
function loopbackHost(host: string): boolean {
  if (host === "localhost" || host === "[::1]") {
    return true;
  }
  const parts = host.split(".");
  return (
    parts.length === 4 &&
    parts[0] === "127" &&
    parts.every((part) => /^(0|[1-9][0-9]{0,2})$/.test(part) && Number(part) <= 255)
  );
}

/**
 * The origin `text` names, as the browser writes origins (scheme and host
 * in lower case, no default port), when `text` is an `http://` or
 * `https://` origin on this computer: scheme, host and optional port, with
 * nothing after; else `null`.
 */
export function loopbackOrigin(text: string): string | null {
  const afterScheme = text.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "");
  if (afterScheme === text || /[/?#@\\]/.test(afterScheme)) {
    return null;
  }
  let url: URL;
  try {
    url = new URL(text);
  } catch {
    return null;
  }
  const good = (url.protocol === "http:" || url.protocol === "https:") && loopbackHost(url.hostname);
  return good ? url.origin : null;
}

/** The mode and bridge from the page's query string `search`. */
export function opened(search: string): Opened {
  const query = new URLSearchParams(search);
  if (query.get("mode") !== "panel") {
    return { mode: "browser", bridge: null };
  }
  const bridge = query.get("bridge");
  return { mode: "panel", bridge: bridge === null ? null : loopbackOrigin(bridge) };
}
