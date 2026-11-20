// Draws the downloads bar (S-20.8): while any row of `GET /admin/downloads`
// runs, a spinner, the name (the row's `source` cut at 26 characters with
// "…", whole on hover, or "<n> downloads"), a bar and the average
// percentage. It watches the shared downloads store, which asks every second
// while a row runs and every 5 seconds otherwise, only while the page shows.
// A part stays for the page's life, so its watch is never stopped.

import { element } from "../../core/frame.ts";
import { downloads, rollup } from "../../services/downloads.ts";

import "./downloads.css";

/** Draws the bar into `host`. */
export function drawBar(host: HTMLElement): void {
  const bar = element("div", "rv-dl-bar");
  bar.setAttribute("role", "status");
  bar.hidden = true;
  const spin = element("span", "rv-dl-spin");
  spin.setAttribute("aria-hidden", "true");
  const name = element("span", "rv-dl-name");
  const track = element("progress", "rv-dl-track");
  track.max = 100;
  const percent = element("span", "rv-dl-pct");
  bar.append(spin, name, track, percent);
  host.append(bar);
  downloads.watch((now) => {
    const shown = rollup(now.rows);
    bar.hidden = shown === null;
    if (shown === null) {
      return;
    }
    if (name.textContent !== shown.label) {
      name.textContent = shown.label;
    }
    if (shown.whole === null) {
      name.removeAttribute("title");
    } else {
      name.title = shown.whole;
    }
    track.value = shown.percent;
    percent.textContent = `${shown.percent}%`;
  });
}
