// Draws the Logs screen (`#/logs`, S-20.36, decision 538) with the page's
// own calls: the log routes through `call` (in a browser only; inside
// Workshop's panel the screen asks for nothing), Follow on the page's timer
// (asking only while the page shows, S-20.5), and the ZIP fetched in a
// browser and saved with the name the Gateway gives (decision 575). It
// gives back the stop the router calls when the screen is left.

import { call, fileInBrowser } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import { every } from "../../core/poll.ts";
import type { Context } from "../../core/registry.ts";
import type { Stop } from "../../core/store.ts";
import { type LogsDeps, openLogs } from "./controller.ts";
import { logsView } from "./draw-logs.ts";

import "./logs.css";

/** Saves `file` as `name` through the browser's own download. */
function save(file: Blob, name: string): void {
  const address = URL.createObjectURL(file);
  const link = element("a", "rv-logs-save");
  link.href = address;
  link.download = name;
  document.body.append(link);
  link.click();
  link.remove();
  // The browser has read it by the next turn; let it go a little later.
  setTimeout(() => URL.revokeObjectURL(address), 10_000);
}

/** The page's own calls. */
const PAGE: LogsDeps = {
  sources: () => call("GET", "/admin/logs/sources"),
  read: (address) => call("GET", address),
  exportLogs: () => fileInBrowser("/admin/logs/export"),
  save,
  every: (ms, task) => every(ms, task),
  now: () => new Date(),
};

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement, context: Context): Stop {
  const own = element("div", "rv-logs-screen");
  host.append(own);
  let screen: ReturnType<typeof openLogs> | undefined;
  const show = logsView(own, {
    choose: (id) => screen?.choose(id),
    follow: () => screen?.follow(),
    exportLogs: () => void screen?.exportLogs(),
    closeExportNote: () => screen?.closeExportNote(),
  });
  screen = openLogs(context.mode, PAGE, show);
  return () => screen?.stop();
}
