// Draws the System section (`#/settings/system`) and connects its Caches
// card (S-20.33) to the Gateway: the cache routes through the page's calls
// (in Workshop's panel, through the bridge), each refusal or failure shown as
// a notice (S-20.6). The card is drawn afresh at each change; the control
// that had the keyboard's focus (a tick box, Contents, Refresh, …) gets it
// back. The mock's other System content is not built yet (feature 35), so
// the section holds only the Caches card.

import { call, envelopeMessage, jsonOf, parsed, report, send } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import type { Stop } from "../../core/store.ts";
import { cachesCard } from "./caches-card.ts";
import { type CachesDeps, type ClearReply, openCaches } from "./caches-controller.ts";

import "./caches.css";

/** The page's own routes. */
const PAGE: CachesDeps = {
  list: (refresh) => call("GET", refresh ? "/admin/caches?refresh=1" : "/admin/caches"),
  entries: (key) => call("GET", `/admin/caches/${encodeURIComponent(key)}`),
  async clear(body): Promise<ClearReply> {
    const answer = await send("POST", "/admin/caches/clear", body);
    const value = jsonOf(answer);
    if (value !== undefined) {
      return { ok: true, value };
    }
    report(answer);
    // Only the Gateway's own refusal says nothing was cleared (S-19.38's
    // 400s); anything else leaves the result unknown.
    const refused = answer !== undefined && answer.status >= 400 && answer.status < 500 && envelopeMessage(parsed(answer.body)) !== undefined;
    return refused ? "refused" : "unknown";
  },
};

/** The `data-focus` name of the control in `place` that has the focus, if any. */
function focused(place: HTMLElement): string | undefined {
  const now = document.activeElement;
  return now instanceof HTMLElement && place.contains(now) ? now.dataset["focus"] : undefined;
}

/** Draws the section into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const place = element("div", "rv-caches-place");
  host.append(place);
  // The control to give the focus back to: kept while a control waits
  // (disabled, so the focus left it), dropped once the focus is elsewhere.
  let wanted: string | undefined;
  const show = (card: HTMLElement): void => {
    const now = document.activeElement;
    if (now !== null && now !== document.body && !place.contains(now)) {
      wanted = undefined;
    } else {
      wanted = focused(place) ?? wanted;
    }
    place.replaceChildren(card);
    const again = wanted === undefined ? null : place.querySelector<HTMLElement>(`[data-focus="${CSS.escape(wanted)}"]`);
    if (again !== null && !(again as HTMLButtonElement).disabled) {
      again.focus();
    }
  };
  // Pressed only after the card is open.
  const caches = openCaches(PAGE, (view) => show(cachesCard(view, (press) => caches.press(press))));
  return () => caches.stop();
}
