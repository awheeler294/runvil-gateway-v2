// The page's core: a placeholder until milestone 4.4 adds the registries of
// screens and parts, the frame, the router and the panel bridge
// (PLAN-MVP2.md, "Page side").

import "./core.css";

/** Starts the page: marks it ready. */
export function start(): void {
  document.documentElement.dataset["ready"] = "true";
}
