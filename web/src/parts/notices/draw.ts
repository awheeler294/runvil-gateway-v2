// Draws the notices the core keeps (core/notices.ts), again at each change;
// a notice's link ("Open its log →", decision 538) closes it and opens the
// log, and its aside shows dim in the link's place.

import { element } from "../../core/frame.ts";
import { type Shown, UNREACHABLE, dismiss, watch } from "../../core/notices.ts";

import "./notices.css";

/** One line: its class, its role for screen readers and its words. */
function line(className: string, role: "alert" | "status", text: string): HTMLElement {
  const shown = element("div", `rv-notice ${className}`);
  shown.setAttribute("role", role);
  shown.append(element("span", "rv-notice-text", text));
  return shown;
}

/** Everything in `now`, in order of weight. */
function lines(now: Shown): HTMLElement[] {
  const drawn: HTMLElement[] = [];
  // The restart notice first; it has no close (S-20.21).
  if (now.restart !== null) {
    drawn.push(line("rv-restart", "status", now.restart));
  }
  if (now.waiting !== null) {
    drawn.push(line("rv-waiting", "status", now.waiting));
  }
  if (now.alert !== null) {
    drawn.push(line("rv-signed-out", "alert", now.alert));
  } else if (now.unreachable) {
    drawn.push(line("rv-unreachable", "alert", UNREACHABLE));
  }
  for (const notice of now.notices) {
    const shown = line(notice.kind === "error" ? "rv-error" : "rv-success", notice.kind === "error" ? "alert" : "status", notice.text);
    const { link } = notice;
    if (link !== undefined) {
      const go = element("button", "rv-notice-link", `${link.label} →`);
      go.type = "button";
      go.addEventListener("click", () => {
        dismiss(notice);
        link.open();
      });
      shown.append(go);
    }
    if (notice.aside !== undefined) {
      shown.append(element("span", "rv-notice-aside", notice.aside));
    }
    const close = element("button", "rv-notice-close", "✕");
    close.type = "button";
    close.title = "Close";
    close.setAttribute("aria-label", "Close this notice");
    close.addEventListener("click", () => dismiss(notice));
    shown.append(close);
    drawn.push(shown);
  }
  return drawn;
}

/** Mounts the notices into `host`. */
export function draw(host: HTMLElement): void {
  host.classList.add("rv-notices");
  watch((now) => host.replaceChildren(...lines(now)));
}
