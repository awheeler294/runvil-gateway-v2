// Draws the Logs screen (`#/logs`, S-20.36, decision 538) with the page's
// own calls: the title, its note and the two tabs of the approved sketch,
// Logs first and Requests with its count (kept in the page's memory, no
// sub-address; PLAN-28.md, proposed decision 7). The log and monitor routes are
// called through `call` in a browser only; inside Workshop's panel each tab
// shows the one line and asks for nothing. Follow and the Requests list
// read again on the page's timer (asking only while the page shows,
// S-20.5); the ZIP is fetched in a browser and saved with the name the
// Gateway gives (decision 575). A link from an error (services/log-links.ts)
// shows the Logs tab with its log. It gives back the stop the router calls
// when the screen is left.

import { call, fileInBrowser, report, send } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import { every } from "../../core/poll.ts";
import type { Context } from "../../core/registry.ts";
import type { Stop } from "../../core/store.ts";
import { library } from "../../services/library.ts";
import { openLog, takeTarget, watchTarget } from "../../services/log-links.ts";
import { requestAddress } from "../../services/requests.ts";
import { type LogsDeps, openLogs } from "./controller.ts";
import { logsView } from "./draw-logs.ts";
import { requestsView } from "./draw-requests.ts";
import { type RequestsDeps, openRequests } from "./requests.ts";
import { makeCleanup } from "../../core/cleanup.ts";

import "./logs.css";
import "./requests.css";

/** The note under the title (the sketch's; decision 601). */
const NOTE = "See what the Gateway and its model servers wrote, for example why a model failed to load, and the recent chats sent to the Gateway.";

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

/** The page's own calls for the Logs tab. */
const PAGE: LogsDeps = {
  sources: () => call("GET", "/admin/logs/sources"),
  read: (address) => call("GET", address),
  exportLogs: () => fileInBrowser("/admin/logs/export"),
  save,
  every: (ms, task) => every(ms, task),
  now: () => new Date(),
};

/** The page's own calls for the Requests tab. */
const MONITOR: RequestsDeps = {
  list: () => call("GET", "/admin/requests"),
  async one(id) {
    const answer = await send("GET", requestAddress(id), null);
    // A row dropped meanwhile (S-21.20) just closes; it is no error to show.
    return answer?.status === 404 ? null : report(answer);
  },
  clear: async () => (await call("DELETE", "/admin/requests")) !== undefined,
  every: (ms, task) => every(ms, task),
  models: (watcher) => library.watch((now) => watcher(now.known ? now.rows.map(({ name, state, error }) => ({ name, state, error })) : null)),
  openLog,
};

/** A tab's button. */
function tabButton(words: string, run: () => void): HTMLButtonElement {
  const made = element("button", "rv-logs-tab", words);
  made.type = "button";
  made.setAttribute("role", "tab");
  made.addEventListener("click", run);
  return made;
}

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement, context: Context): Stop {
  const own = element("div", "rv-logs-screen");
  const top = element("div", "rv-logs-top");
  top.append(element("h1", "rv-logs-title", "Logs"), element("p", "rv-logs-note", NOTE));
  const tabs = element("div", "rv-logs-tabs");
  tabs.setAttribute("role", "tablist");
  const logsHost = element("div", "rv-logs-tab-logs");
  const requestsHost = element("div", "rv-logs-tab-requests");
  own.append(top, tabs, logsHost, requestsHost);
  host.append(own);

  let tab: "logs" | "requests" = "logs";
  let count: number | null = null;
  let screen: ReturnType<typeof openLogs> | undefined;
  let requests: ReturnType<typeof openRequests> | undefined;
  const logsTab = tabButton("Logs", () => show("logs"));
  const requestsTab = tabButton("Requests", () => show("requests"));
  const counted = element("span", "rv-logs-count");
  requestsTab.append(counted);
  tabs.append(logsTab, requestsTab);

  const drawTabs = (): void => {
    for (const [button, mine] of [
      [logsTab, "logs"],
      [requestsTab, "requests"],
    ] as const) {
      button.className = tab === mine ? "rv-logs-tab rv-on" : "rv-logs-tab";
      button.setAttribute("aria-selected", String(tab === mine));
    }
    counted.textContent = count === null ? "" : ` ${count.toLocaleString("en-US")}`;
  };
  const show = (which: "logs" | "requests"): void => {
    tab = which;
    logsHost.hidden = which !== "logs";
    requestsHost.hidden = which !== "requests";
    requests?.visible(which === "requests");
    drawTabs();
  };

  const showLogs = logsView(logsHost, {
    choose: (id) => screen?.choose(id),
    follow: () => screen?.follow(),
    exportLogs: () => void screen?.exportLogs(),
    closeExportNote: () => screen?.closeExportNote(),
  });
  const showRequests = requestsView(requestsHost, {
    open: (id) => requests?.open(id),
    askClear: () => requests?.askClear(),
    cancelClear: () => requests?.cancelClear(),
    clear: () => void requests?.clear(),
    openLog: (id) => requests?.openLog(id),
  });
  screen = openLogs(context.mode, PAGE, showLogs, takeTarget());
  requests = openRequests(context.mode, MONITOR, (view) => {
    showRequests(view);
    count = view.kind === "shown" ? view.count : null;
    drawTabs();
  });
  // A link opened while this screen shows (from a Requests row).
  const unwatch = watchTarget(() => {
    const target = takeTarget();
    if (target !== null) {
      show("logs");
      screen?.open(target);
    }
  });
  // Run last added first: the target watch stops first, then the screen, then the requests tab.
  const cleanup = makeCleanup();
  cleanup.add(() => requests?.stop());
  cleanup.add(() => screen?.stop());
  cleanup.add(unwatch);
  show("logs");
  return cleanup.run;
}
