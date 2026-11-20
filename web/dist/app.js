(() => {
  // src/core/registry.ts
  var HASH = /^#\/[a-z0-9-]+(\/[a-z0-9-]+)*$/;
  var screens = [];
  var parts = [];
  function registerScreen(screen) {
    if (!HASH.test(screen.hash)) {
      throw new Error(`the screen address ${JSON.stringify(screen.hash)} is not of the form #/name`);
    }
    if (screens.some((known) => known.hash === screen.hash)) {
      throw new Error(`the screen address ${screen.hash} is signed up twice`);
    }
    screens.push(screen);
  }
  function registerPart(part) {
    parts.push(part);
  }
  function screensFor(mode2) {
    return screens.filter((screen) => screen.modes.includes(mode2));
  }
  function partsFor(slot, mode2) {
    return parts.filter((part) => part.slot === slot && part.modes.includes(mode2)).sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  }

  // src/core/frame.ts
  var PRODUCT = "Runvil Gateway";
  function element(tag, className, text5) {
    const made = document.createElement(tag);
    made.className = className;
    if (text5 !== void 0) {
      made.textContent = text5;
    }
    return made;
  }
  function titleBar(back, screenName, right) {
    const bar = element("header", "rv-titlebar");
    const mark2 = element("img", "rv-mark");
    mark2.src = "icons/runvil-icon.png";
    mark2.srcset = "icons/runvil-icon.png 1x, icons/runvil-icon@2x.png 2x";
    mark2.alt = "";
    mark2.width = 32;
    mark2.height = 32;
    const section = element("div", "rv-section");
    section.append(back, screenName);
    bar.append(mark2, element("span", "rv-product", PRODUCT), section, right);
    return bar;
  }
  function rail(screens2) {
    const nav = element("nav", "rv-rail rv-collapsed");
    nav.setAttribute("aria-label", "Screens");
    const toggle = element("button", "rv-rail-toggle", "›");
    toggle.type = "button";
    const widen = (wide) => {
      nav.classList.toggle("rv-collapsed", !wide);
      toggle.textContent = wide ? "‹" : "›";
      toggle.title = wide ? "Narrow the menu" : "Widen the menu";
      toggle.setAttribute("aria-expanded", String(wide));
    };
    widen(false);
    toggle.addEventListener("click", () => widen(nav.classList.contains("rv-collapsed")));
    nav.append(toggle);
    const entries = /* @__PURE__ */ new Map();
    for (const screen of screens2) {
      if (screen.menu === void 0) {
        continue;
      }
      const entry = element("a", "rv-rail-item");
      entry.href = screen.hash;
      entry.title = screen.menu.label;
      const icon = element("span", "rv-rail-icon", screen.menu.icon);
      icon.setAttribute("aria-hidden", "true");
      entry.append(icon, element("span", "rv-rail-label", screen.menu.label));
      nav.append(entry);
      entries.set(screen.hash, entry);
    }
    return { nav, entries };
  }
  function mountParts(slot, host, context) {
    for (const part of partsFor(slot, context.mode)) {
      const own = element("div", "rv-part");
      host.append(own);
      part.mount(own, context);
    }
  }
  function buildFrame(root, context) {
    const screenName = element("h1", "rv-screen-name");
    const back = element("a", "rv-back", "← Back");
    back.hidden = true;
    const slots = {
      "titlebar.right": element("div", "rv-slot rv-titlebar-right"),
      "screen.top": element("div", "rv-slot rv-screen-top")
    };
    const { nav, entries } = rail(screensFor(context.mode));
    const host = element("section", "rv-screen");
    const content = element("main", "rv-content");
    content.append(slots["screen.top"], host);
    const body = element("div", "rv-body");
    body.append(nav, content);
    const frame = element("div", "rv-frame");
    frame.append(titleBar(back, screenName, slots["titlebar.right"]), body);
    root.replaceChildren(frame);
    for (const slot of Object.keys(slots)) {
      mountParts(slot, slots[slot], context);
    }
    return {
      host,
      slot: (slot) => slots[slot],
      shown(screen) {
        screenName.textContent = screen?.title ?? "";
        back.hidden = screen?.back === void 0;
        back.href = screen?.back ?? "";
        const lit = screen?.menu === void 0 ? screen?.back : screen.hash;
        for (const [hash, entry] of entries) {
          const active = lit === hash;
          entry.classList.toggle("rv-active", active);
          if (active) {
            entry.setAttribute("aria-current", "page");
          } else {
            entry.removeAttribute("aria-current");
          }
        }
      }
    };
  }

  // src/core/notices.ts
  var UNREACHABLE = "Can't reach the Gateway. Is it running?";
  var shown = { notices: [], unreachable: false, alert: null, waiting: null };
  var watchers = /* @__PURE__ */ new Set();
  function change(next) {
    shown = next;
    for (const watcher of watchers) {
      watcher(shown);
    }
  }
  function notify(kind, text5) {
    if (shown.notices.some((notice) => notice.kind === kind && notice.text === text5)) {
      return;
    }
    change({ ...shown, notices: [...shown.notices, { kind, text: text5 }] });
  }
  function dismiss(notice) {
    change({ ...shown, notices: shown.notices.filter((known) => known !== notice) });
  }
  function setUnreachable(unreachable) {
    if (shown.unreachable !== unreachable) {
      change({ ...shown, unreachable });
    }
  }
  function isUnreachable() {
    return shown.unreachable;
  }
  function setAlert(text5) {
    change({ ...shown, alert: text5, unreachable: false });
  }
  function setWaiting(text5) {
    change({ ...shown, waiting: text5 });
  }
  function watch(watcher) {
    const own = (now) => watcher(now);
    watchers.add(own);
    own(shown);
    return () => {
      watchers.delete(own);
    };
  }

  // src/core/api.ts
  var NOT_SIGNED_IN = "This page isn't signed in to the Gateway. Open Settings from the Gateway's tray icon. (After the Gateway restarts, open it again from there.)";
  var KEY_REFUSED = "Workshop's key for the Gateway was refused.";
  var THIS_COMPUTER_ONLY = "The Settings page works only on the computer the Gateway runs on.";
  var state = "inert";
  var mode = "browser";
  var transport = () => Promise.resolve({ status: 0, body: "", contentType: null });
  var announcer = () => void 0;
  var SHARED_MS = 1e3;
  var asked = /* @__PURE__ */ new Map();
  async function fetched(method, path, body, signal) {
    const init = { method, credentials: "same-origin", cache: "no-store" };
    if (signal !== void 0) {
      init.signal = signal;
    }
    if (body !== null) {
      init.body = body;
      init.headers = { "content-type": "application/json" };
    }
    try {
      const response = await fetch(path, init);
      return {
        status: response.status,
        body: await response.text(),
        contentType: response.headers.get("content-type")
      };
    } catch {
      return { status: 0, body: "", contentType: null };
    }
  }
  function unreadable(status) {
    return `The Gateway sent an answer this page can't read (${status}).`;
  }
  function connect(opened2, bridge, tell) {
    mode = opened2;
    transport = bridge ?? fetched;
    announcer = tell ?? (() => void 0);
    state = "live";
  }
  function announce(action) {
    if (state === "live" && mode === "panel") {
      announcer(action);
    }
  }
  function live() {
    return state === "live";
  }
  function isJson(contentType) {
    const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
    return type === "application/json" || type.endsWith("+json");
  }
  function parsed(text5) {
    try {
      return JSON.parse(text5);
    } catch {
      return void 0;
    }
  }
  function envelopeMessage(value) {
    if (value === null || typeof value !== "object") {
      return void 0;
    }
    const error = value["error"];
    if (error === null || typeof error !== "object") {
      return void 0;
    }
    const message = error["message"];
    return typeof message === "string" ? message : void 0;
  }
  function read(answer) {
    if (answer.status === 0) {
      setUnreachable(true);
      return void 0;
    }
    setUnreachable(false);
    if (answer.status === 401) {
      state = "signed-out";
      setAlert(mode === "panel" ? KEY_REFUSED : NOT_SIGNED_IN);
      return void 0;
    }
    const value = isJson(answer.contentType) ? parsed(answer.body) : void 0;
    if (answer.status >= 200 && answer.status < 300 && value !== void 0) {
      return value;
    }
    const message = envelopeMessage(value);
    if (message !== void 0 && answer.status >= 400) {
      notify("error", message);
    } else if (answer.status === 403) {
      notify("error", THIS_COMPUTER_ONLY);
    } else {
      notify("error", unreadable(answer.status));
    }
    return void 0;
  }
  async function call(method, path, body = null) {
    return report(await send(method, path, body));
  }
  async function send(method, path, body, signal) {
    if (!path.startsWith("/admin/")) {
      throw new Error(`the page calls only /admin/ routes, not ${path}`);
    }
    const usable = () => state === "live" && signal?.aborted !== true;
    if (!usable()) {
      return void 0;
    }
    const answer = await transport(method, path, body, signal);
    return usable() ? answer : void 0;
  }
  function report(answer) {
    return answer === void 0 ? void 0 : read(answer);
  }
  function jsonOf(answer) {
    if (answer === void 0 || answer.status < 200 || answer.status >= 300 || !isJson(answer.contentType)) {
      return void 0;
    }
    return parsed(answer.body);
  }
  function get(path) {
    const last = asked.get(path);
    if (last !== void 0 && Date.now() - last.at < SHARED_MS) {
      return last.answer;
    }
    const entry = { at: Date.now(), answer: call("GET", path) };
    asked.set(path, entry);
    return entry.answer;
  }
  function forget(path) {
    asked.delete(path);
  }

  // src/core/poll.ts
  var UNREACHABLE_MS = 5e3;
  var PAGE = {
    live,
    unreachable: isUnreachable,
    showing: () => document.visibilityState === "visible",
    whenShown(run) {
      document.addEventListener("visibilitychange", run, { once: true });
      return () => document.removeEventListener("visibilitychange", run);
    },
    setTimeout: (run, ms) => setTimeout(run, ms),
    clearTimeout: (handle) => clearTimeout(handle)
  };
  function repeat(intervalMs, task, env) {
    let stopped = false;
    let round = 0;
    const timers = /* @__PURE__ */ new Set();
    let unwatch;
    const clear = () => {
      for (const timer of timers) {
        env.clearTimeout(timer);
      }
      timers.clear();
      unwatch?.();
      unwatch = void 0;
    };
    const later = (delay, run) => {
      const timer = env.setTimeout(() => {
        timers.delete(timer);
        run();
      }, delay);
      timers.add(timer);
    };
    const tick = () => {
      clear();
      if (stopped || !env.live()) {
        return;
      }
      if (!env.showing()) {
        unwatch = env.whenShown(tick);
        return;
      }
      round += 1;
      const mine = round;
      const go = (delay) => {
        if (mine === round && !stopped) {
          round += 1;
          clear();
          later(delay, tick);
        }
      };
      later(intervalMs, () => go(0));
      void task().catch(() => void 0).finally(() => go(env.unreachable() ? Math.min(intervalMs, UNREACHABLE_MS) : intervalMs));
    };
    tick();
    return {
      stop() {
        stopped = true;
        clear();
      },
      now: () => tick()
    };
  }
  var byRoute = /* @__PURE__ */ new Map();
  function every(intervalMs, task, route, env = PAGE) {
    const repeater = repeat(intervalMs, task, env);
    if (route === void 0) {
      return () => repeater.stop();
    }
    const own = byRoute.get(route) ?? /* @__PURE__ */ new Set();
    byRoute.set(route, own);
    own.add(repeater);
    return () => {
      repeater.stop();
      own.delete(repeater);
      if (own.size === 0 && byRoute.get(route) === own) {
        byRoute.delete(route);
      }
    };
  }
  function askAgain(route) {
    forget(route);
    for (const repeater of byRoute.get(route) ?? []) {
      repeater.now();
    }
  }

  // src/core/store.ts
  function makeStore(initial, start2) {
    let value = initial;
    let text5 = JSON.stringify(initial);
    const watchers2 = /* @__PURE__ */ new Set();
    let working;
    return {
      store: {
        now: () => value,
        watch(watcher) {
          const own = (now) => watcher(now);
          watchers2.add(own);
          own(value);
          if (working === void 0) {
            working = start2();
          }
          return () => {
            if (!watchers2.delete(own) || watchers2.size > 0) {
              return;
            }
            const stop = working;
            working = void 0;
            stop?.();
          };
        }
      },
      set(next) {
        const nextText = JSON.stringify(next);
        if (nextText === text5) {
          return;
        }
        value = next;
        text5 = nextText;
        for (const watcher of [...watchers2]) {
          watcher(value);
        }
      }
    };
  }

  // src/core/hardware.ts
  var SYSTEM = "/admin/system";
  var HARDWARE_EVERY_MS = 15e3;
  function systemSource(deps) {
    const made = makeStore(
      void 0,
      () => deps.every(HARDWARE_EVERY_MS, async () => {
        const answer = await deps.ask();
        if (answer !== void 0) {
          made.set(answer);
        }
      })
    );
    return made.store;
  }
  var systemAnswers = systemSource({
    ask: () => get(SYSTEM),
    every: (intervalMs, task) => every(intervalMs, task, SYSTEM)
  });

  // src/core/pill.ts
  var NOT_YET = "…";
  function pill(host, look) {
    const shown2 = element("div", "rv-pill");
    shown2.title = look.label;
    const icon = element("span", "rv-pill-icon", look.icon);
    icon.setAttribute("aria-hidden", "true");
    const value = element("b", "rv-pill-value", NOT_YET);
    shown2.append(icon, value, element("span", "rv-pill-unit", look.unit));
    host.append(shown2);
    return (text5) => {
      value.textContent = text5;
    };
  }
  function hardwarePill(host, look, read2) {
    const set = pill(host, look);
    systemAnswers.watch((system) => {
      const text5 = system === void 0 ? void 0 : read2(system);
      if (text5 !== void 0) {
        set(text5);
      }
    });
  }
  var GIB = 1024 ** 3;
  function gib(bytes) {
    const value = bytes / GIB;
    return `${value < 100 ? value.toFixed(1) : Math.round(value).toString()} GiB`;
  }
  function field(value, key) {
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return void 0;
    }
    return value[key];
  }
  function amount(value) {
    return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : void 0;
  }

  // src/parts/cpu/register.ts
  function cpu(system) {
    const cores = field(system, "cpu");
    const physical = amount(field(cores, "physical_cores"));
    const logical = amount(field(cores, "logical_cores"));
    if (physical === void 0 && logical === void 0) {
      return void 0;
    }
    return `${physical ?? "—"}/${logical ?? "—"}`;
  }
  registerPart({
    slot: "titlebar.right",
    modes: ["browser", "panel"],
    order: 40,
    mount(host) {
      hardwarePill(host, { icon: "▦", unit: "CPU", label: "Processor: physical and logical cores" }, cpu);
    }
  });

  // src/parts/disk/register.ts
  function disk(system) {
    const free = amount(field(field(system, "disk"), "free_gb"));
    return free === void 0 ? void 0 : gib(free * 1e9);
  }
  registerPart({
    slot: "titlebar.right",
    modes: ["browser", "panel"],
    order: 30,
    mount(host) {
      hardwarePill(host, { icon: "◔", unit: "free", label: "Free disk space for the Gateway's folders" }, disk);
    }
  });

  // src/services/library.ts
  var LIBRARY = "/admin/library";
  var LIST_EVERY_MS = 5e3;
  function at(value, key) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value[key] : void 0;
  }
  function text(value, fallback) {
    return typeof value === "string" ? value : fallback;
  }
  function readRow(value) {
    const name = at(value, "name");
    if (typeof name !== "string" || name === "") {
      return void 0;
    }
    const title = text(at(value, "title"), "");
    const size2 = at(value, "size_bytes");
    return {
      name,
      title: title === "" ? name : title,
      author: text(at(value, "author"), ""),
      quant: text(at(value, "quant"), ""),
      repo: text(at(value, "repo"), null),
      downloaded: at(value, "downloaded") === true,
      sizeBytes: typeof size2 === "number" && Number.isFinite(size2) && size2 > 0 ? size2 : 0,
      state: text(at(value, "state"), "unloaded"),
      error: text(at(value, "error"), null),
      loaded: at(value, "loaded") === true,
      removable: at(value, "removable") === true
    };
  }
  function readLibrary(value) {
    const models = at(value, "models");
    if (!Array.isArray(models)) {
      return void 0;
    }
    return models.map(readRow).filter((row) => row !== void 0);
  }
  function libraryStore(deps) {
    let asked2 = 0;
    let used = 0;
    const made = makeStore({ known: false, rows: [] }, () => deps.every(LIST_EVERY_MS, () => ask(false)));
    async function ask(fresh) {
      asked2 += 1;
      const mine = asked2;
      const value = await deps.ask(fresh);
      if (value === void 0 || mine < used) {
        return;
      }
      const rows = readLibrary(value);
      if (rows === void 0) {
        deps.unreadable();
        return;
      }
      used = mine;
      made.set({ known: true, rows });
    }
    return { ...made.store, refresh: () => ask(true) };
  }
  var library = libraryStore({
    ask(fresh) {
      if (fresh) {
        forget(LIBRARY);
      }
      return get(LIBRARY);
    },
    every: (intervalMs, task) => every(intervalMs, task, LIBRARY),
    unreadable: () => notify("error", unreadable(200))
  });

  // src/services/downloads.ts
  var DOWNLOADS = "/admin/downloads";
  var RUNNING_EVERY_MS = 1e3;
  var IDLE_EVERY_MS = 5e3;
  function at2(value, key) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value[key] : void 0;
  }
  function text2(value, fallback) {
    return typeof value === "string" ? value : fallback;
  }
  function readRow2(value) {
    const source = at2(value, "source");
    if (typeof source !== "string" || source === "") {
      return void 0;
    }
    const id = at2(value, "id");
    const fraction = at2(value, "fraction");
    return {
      id: typeof id === "number" && Number.isInteger(id) && id >= 0 ? id : null,
      source,
      status: text2(at2(value, "status"), ""),
      error: text2(at2(value, "error"), null),
      fraction: typeof fraction === "number" && Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : null,
      model: text2(at2(value, "model"), null),
      startedBy: text2(at2(value, "started_by"), "download")
    };
  }
  function readDownloads(value) {
    const rows = at2(value, "downloads");
    return Array.isArray(rows) ? rows.map(readRow2).filter((row) => row !== void 0) : void 0;
  }
  function dueToAsk(rows, sinceMs) {
    return sinceMs >= (rows.some((row) => row.status === "running") ? RUNNING_EVERY_MS : IDLE_EVERY_MS);
  }
  function percentOf(fraction) {
    return fraction === null ? 0 : Math.floor(Math.min(1, Math.max(0, fraction)) * 100);
  }
  var NAME_MAX = 26;
  function rollup(rows) {
    const running = rows.filter((row) => row.status === "running");
    const first = running[0];
    if (first === void 0) {
      return null;
    }
    const average = running.reduce((sum, row) => sum + (row.fraction ?? 0), 0) / running.length;
    if (running.length > 1) {
      return { label: `${running.length} downloads`, whole: null, percent: percentOf(average) };
    }
    const characters = Array.from(first.source);
    return characters.length > NAME_MAX ? { label: `${characters.slice(0, NAME_MAX).join("")}…`, whole: first.source, percent: percentOf(average) } : { label: first.source, whole: null, percent: percentOf(average) };
  }
  function runningFor(rows, source) {
    const wanted = source.toLowerCase();
    return rows.find((row) => row.status === "running" && row.source.toLowerCase() === wanted);
  }
  function endings(seen, rows) {
    const listed = new Set(rows.map((row) => row.id));
    const next = new Set([...seen].filter((id) => listed.has(id)));
    const notices = [];
    for (const row of rows) {
      if (row.id === null) {
        continue;
      }
      if (row.status === "running") {
        next.add(row.id);
      } else if (next.delete(row.id)) {
        if (row.status === "done") {
          notices.push({ kind: "success", text: `Download finished: ${row.source}` });
        } else if (row.status === "cancelled") {
          notices.push({ kind: "error", text: "Download cancelled" });
        } else {
          notices.push({ kind: "error", text: `Download failed: ${row.error ?? row.source}` });
        }
      }
    }
    return { notices, seen: next };
  }
  function downloadsStore(deps) {
    let seen = /* @__PURE__ */ new Set();
    let lastAsked = Number.NEGATIVE_INFINITY;
    let asked2 = 0;
    let used = 0;
    let following;
    const made = makeStore(
      { known: false, rows: [], starting: [], cancelling: [] },
      () => deps.every(RUNNING_EVERY_MS, async () => {
        if (dueToAsk(made.store.now().rows, deps.now() - lastAsked)) {
          await ask();
        }
      })
    );
    const change2 = (next) => made.set({ ...made.store.now(), ...next });
    async function ask() {
      lastAsked = deps.now();
      asked2 += 1;
      const mine = asked2;
      const value = deps.report(await deps.send("GET", DOWNLOADS, null));
      if (value === void 0 || mine < used) {
        return;
      }
      const rows = readDownloads(value);
      if (rows === void 0) {
        return;
      }
      used = mine;
      const ended = endings(seen, rows);
      seen = ended.seen;
      for (const notice of ended.notices) {
        deps.notify(notice.kind, notice.text);
      }
      change2({ known: true, rows });
      const runs = rows.some((row) => row.status === "running");
      if (runs && following === void 0) {
        following = made.store.watch(() => void 0);
      } else if (!runs && following !== void 0) {
        const stop = following;
        following = void 0;
        stop();
      }
      if (ended.notices.length > 0) {
        deps.ended();
      }
    }
    return {
      ...made.store,
      async start(source) {
        const key = source.toLowerCase();
        const now = made.store.now();
        if (now.starting.includes(key) || runningFor(now.rows, source) !== void 0) {
          return;
        }
        change2({ starting: [...now.starting, key] });
        try {
          const answer = await deps.send("POST", DOWNLOADS, JSON.stringify({ source }));
          const job = deps.report(answer);
          const id = at2(job, "id");
          if (answer !== void 0 && (answer.status === 200 || answer.status === 202)) {
            if (typeof id === "number" && Number.isInteger(id)) {
              seen.add(id);
            }
            deps.announce("download-started");
          }
          await ask();
        } finally {
          change2({ starting: made.store.now().starting.filter((one) => one !== key) });
        }
      },
      async cancel(id) {
        if (made.store.now().cancelling.includes(id)) {
          return;
        }
        change2({ cancelling: [...made.store.now().cancelling, id] });
        try {
          deps.report(await deps.send("DELETE", `${DOWNLOADS}/${id}`, null));
          await ask();
        } finally {
          change2({ cancelling: made.store.now().cancelling.filter((one) => one !== id) });
        }
      }
    };
  }
  var downloads = downloadsStore({
    send,
    report,
    every: (intervalMs, task) => every(intervalMs, task, DOWNLOADS),
    now: () => Date.now(),
    notify,
    ended() {
      askAgain(SYSTEM);
      void library.refresh();
    },
    announce
  });

  // src/parts/downloads/draw.ts
  function drawBar(host) {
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
      const shown2 = rollup(now.rows);
      bar.hidden = shown2 === null;
      if (shown2 === null) {
        return;
      }
      if (name.textContent !== shown2.label) {
        name.textContent = shown2.label;
      }
      if (shown2.whole === null) {
        name.removeAttribute("title");
      } else {
        name.title = shown2.whole;
      }
      track.value = shown2.percent;
      percent.textContent = `${shown2.percent}%`;
    });
  }

  // src/parts/downloads/register.ts
  registerPart({
    slot: "titlebar.right",
    modes: ["browser"],
    order: 5,
    mount: drawBar
  });

  // src/parts/notices/draw.ts
  function line(className, role, text5) {
    const shown2 = element("div", `rv-notice ${className}`);
    shown2.setAttribute("role", role);
    shown2.append(element("span", "rv-notice-text", text5));
    return shown2;
  }
  function lines(now) {
    const drawn = [];
    if (now.waiting !== null) {
      drawn.push(line("rv-waiting", "status", now.waiting));
    }
    if (now.alert !== null) {
      drawn.push(line("rv-signed-out", "alert", now.alert));
    } else if (now.unreachable) {
      drawn.push(line("rv-unreachable", "alert", UNREACHABLE));
    }
    for (const notice of now.notices) {
      const shown2 = line(notice.kind === "error" ? "rv-error" : "rv-success", notice.kind === "error" ? "alert" : "status", notice.text);
      const close = element("button", "rv-notice-close", "✕");
      close.type = "button";
      close.title = "Close";
      close.setAttribute("aria-label", "Close this notice");
      close.addEventListener("click", () => dismiss(notice));
      shown2.append(close);
      drawn.push(shown2);
    }
    return drawn;
  }
  function draw(host) {
    host.classList.add("rv-notices");
    watch((now) => host.replaceChildren(...lines(now)));
  }

  // src/parts/notices/register.ts
  registerPart({
    slot: "screen.top",
    modes: ["browser", "panel"],
    mount: draw
  });

  // src/parts/ram/register.ts
  function ram(system) {
    const total = amount(field(field(system, "ram"), "total_bytes"));
    return total === void 0 ? void 0 : gib(total);
  }
  registerPart({
    slot: "titlebar.right",
    modes: ["browser", "panel"],
    order: 20,
    mount(host) {
      hardwarePill(host, { icon: "≡", unit: "RAM", label: "The computer's memory" }, ram);
    }
  });

  // src/parts/vram/register.ts
  function vram(system) {
    const cards = field(system, "gpus");
    if (!Array.isArray(cards)) {
      return void 0;
    }
    if (cards.length === 0) {
      return "—";
    }
    const total = amount(field(cards[0], "total_bytes"));
    return total === void 0 ? void 0 : gib(total);
  }
  registerPart({
    slot: "titlebar.right",
    modes: ["browser", "panel"],
    order: 10,
    mount(host) {
      hardwarePill(host, { icon: "▣", unit: "VRAM", label: "Graphics memory: the first graphics card's total" }, vram);
    }
  });

  // src/services/system.ts
  function readMemory(system) {
    const cards = field(system, "gpus");
    let card;
    if (Array.isArray(cards)) {
      const first = cards[0];
      card = cards.length === 0 ? null : {
        free: amount(field(first, "free_bytes")) ?? null,
        total: amount(field(first, "total_bytes")) ?? null
      };
    }
    return { card, ramFree: amount(field(field(system, "ram"), "free_bytes")) };
  }
  function merged(last, next) {
    return {
      card: next.card === void 0 ? last.card : next.card,
      ramFree: next.ramFree ?? last.ramFree
    };
  }
  var OVERHEAD = 1.2;
  function fitFor(sizeBytes, memory2) {
    if (!Number.isFinite(sizeBytes) || sizeBytes < 0 || memory2.card === void 0) {
      return void 0;
    }
    const need = sizeBytes * OVERHEAD;
    const tiers = [];
    if (memory2.card !== null) {
      tiers.push([memory2.card.free, { label: "Fits GPU", tone: "ok" }]);
      tiers.push([memory2.card.total, { label: "Partial offload", tone: "tight" }]);
    }
    tiers.push([memory2.ramFree, { label: "CPU only", tone: "tight" }]);
    for (const [room, fit] of tiers) {
      if (room === null || room === void 0) {
        return void 0;
      }
      if (need < room) {
        return fit;
      }
    }
    return { label: "Too large", tone: "no" };
  }
  function memoryStore(system) {
    const made = makeStore(
      { card: void 0, ramFree: void 0 },
      () => system.watch((answer) => {
        if (answer !== void 0) {
          made.set(merged(made.store.now(), readMemory(answer)));
        }
      })
    );
    return made.store;
  }
  var memory = memoryStore(systemAnswers);
  function readDiskFree(system) {
    const free = amount(field(field(system, "disk"), "free_gb"));
    return free === void 0 ? void 0 : free * 1e9;
  }
  function diskStore(system) {
    const made = makeStore(
      void 0,
      () => system.watch((answer) => {
        const free = answer === void 0 ? void 0 : readDiskFree(answer);
        if (free !== void 0) {
          made.set(free);
        }
      })
    );
    return made.store;
  }
  var diskFree = diskStore(systemAnswers);

  // src/screens/discover/label.ts
  var digit = (code) => code !== void 0 && code >= "0" && code <= "9";
  var word = (code) => code !== void 0 && /^[A-Za-z0-9_]$/.test(code);
  function literal(text5, at5, wanted) {
    return text5.slice(at5, at5 + wanted.length).toLowerCase() === wanted ? at5 + wanted.length : void 0;
  }
  function digits(text5, at5) {
    if (at5 === void 0) {
      return void 0;
    }
    let end = at5;
    while (digit(text5[end])) {
      end += 1;
    }
    return end > at5 ? end : void 0;
  }
  function rest(text5, at5) {
    let end = at5;
    while (word(text5[end])) {
      end += 1;
    }
    return end;
  }
  function someRest(text5, at5) {
    if (at5 === void 0) {
      return void 0;
    }
    const end = rest(text5, at5);
    return end > at5 ? end : void 0;
  }
  var starts = (text5, at5) => at5 === 0 || "-_./\\ ".includes(text5[at5 - 1] ?? "");
  var ends = (text5, at5) => at5 === text5.length || "-./\\".includes(text5[at5] ?? "");
  function bpw(text5, at5) {
    let end = digits(text5, literal(text5, at5, "-"));
    if (end === void 0) {
      return void 0;
    }
    const dot = literal(text5, end, ".");
    if (dot !== void 0) {
      end = digits(text5, dot);
    }
    return end === void 0 ? void 0 : literal(text5, end, "bpw");
  }
  function forms(text5, at5) {
    const whole = (end) => end === text5.length ? end : void 0;
    const after = (end, wanted) => end === void 0 ? void 0 : literal(text5, end, wanted);
    const q = digits(text5, literal(text5, at5, "q"));
    const mx = literal(text5, at5, "mxfp");
    const nv = literal(text5, at5, "nvfp");
    const found = [
      [whole(mx === void 0 ? void 0 : rest(text5, mx)), false],
      [whole(nv === void 0 ? void 0 : rest(text5, nv)), false],
      [someRest(text5, after(digits(text5, literal(text5, at5, "iq")), "_")), false],
      [digits(text5, after(digits(text5, literal(text5, at5, "tq")), "_")), false],
      [someRest(text5, after(q, "_k_")), false],
      [digits(text5, after(q, "_")), false],
      [after(q, "_k"), false],
      [literal(text5, at5, "bf16"), true],
      [literal(text5, at5, "f16"), true],
      [literal(text5, at5, "f32"), true]
    ];
    return found.filter((one) => one[0] !== void 0);
  }
  function quantAt(text5, at5) {
    const tryFrom = (core2) => {
      for (const [end, float] of forms(text5, core2)) {
        const suffix = bpw(text5, end);
        const last = suffix !== void 0 && ends(text5, suffix) ? suffix : end;
        if (ends(text5, last)) {
          return [last, float];
        }
      }
      return void 0;
    };
    const core = literal(text5, at5, "ud-") ?? at5;
    return tryFrom(core) ?? (core !== at5 ? tryFrom(at5) : void 0);
  }
  function firstQuant(text5) {
    const found = [];
    let at5 = 0;
    while (at5 < text5.length) {
      const quant = starts(text5, at5) ? quantAt(text5, at5) : void 0;
      if (quant === void 0) {
        at5 += 1;
      } else {
        found.push({ text: text5.slice(at5, quant[0]), float: quant[1] });
        at5 = quant[0];
      }
    }
    return (found.find((one) => !one.float) ?? found[0])?.text;
  }
  function stem(name) {
    const dot = name.lastIndexOf(".");
    const bare = dot >= 0 ? name.slice(0, dot) : name;
    return /-\d{5}-of-\d{5}$/.test(bare) ? bare.slice(0, -15) : bare;
  }
  function fileLabel(path) {
    const parts2 = path.split("/");
    const name = stem(parts2.pop() ?? "");
    const fromFolders = () => {
      for (const folder of [...parts2].reverse()) {
        const found = firstQuant(folder);
        if (found !== void 0) {
          return found;
        }
      }
      return void 0;
    };
    return firstQuant(name) ?? fromFolders() ?? name.split("-").pop() ?? name;
  }
  function isHelper(lower) {
    const parts2 = lower.split("/");
    const name = parts2.pop() ?? "";
    const folder = parts2.pop() ?? "";
    const bare = stem(name);
    const dspark = bare.lastIndexOf("-dspark-");
    const quant = dspark >= 0 ? bare.slice(dspark + "-dspark-".length) : "";
    const isQuant = quant !== "" && quantAt(quant, 0)?.[0] === quant.length;
    return ["mtp-", "dspark-", "dflash-", "eagle3-", "lilicorr-"].some((start2) => name.startsWith(start2)) || folder === "mtp" || folder === "dspark" || isQuant;
  }
  function isModelFile(path) {
    const lower = path.toLowerCase();
    const parts2 = lower.split("/");
    const name = parts2[parts2.length - 1] ?? "";
    const safe = parts2.every((part) => part !== "" && part !== "." && part !== ".." && !part.includes("\\"));
    return safe && name.endsWith(".gguf") && name.length > 5 && !name.includes("mmproj") && !name.startsWith("imatrix") && !isHelper(lower);
  }

  // src/screens/discover/search.ts
  var SECTIONS = /* @__PURE__ */ new Set(["models", "datasets", "spaces", "collections", "blog", "docs", "posts"]);
  var named = (part) => part !== void 0 && part !== "" && !/^\.+$/.test(part);
  var PAIR = /^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)$/;
  function parseInput(text5) {
    const trimmed = text5.trim();
    const link = /^https:\/\/(?:huggingface\.co|hf\.co)\/([^?#]*)/i.exec(trimmed);
    if (link !== null) {
      const parts2 = (link[1] ?? "").split("/").filter((part) => part !== "");
      const from = SECTIONS.has((parts2[0] ?? "").toLowerCase()) ? 1 : 0;
      const owner = parts2[from];
      const name = parts2[from + 1];
      if (named(owner) && named(name)) {
        return { kind: "repo", owner, name };
      }
      return { kind: "words", q: owner !== void 0 && name !== void 0 ? trimmed : parts2.join(" ") };
    }
    const pair = PAIR.exec(trimmed);
    if (pair !== null && named(pair[1]) && named(pair[2])) {
      return { kind: "repo", owner: pair[1], name: pair[2] };
    }
    return { kind: "words", q: trimmed };
  }
  var SORTS = [
    { label: "Most downloads", value: "downloads" },
    { label: "Trending", value: "trendingScore" },
    { label: "Newest", value: "lastModified" }
  ];
  var CHIPS = [
    { label: "Chat", tags: ["text-generation"] },
    { label: "Embedding", tags: ["feature-extraction", "sentence-similarity"] },
    { label: "Reranker", tags: ["text-classification"] },
    { label: "STT", tags: ["automatic-speech-recognition"] },
    { label: "Image", tags: ["text-to-image"] },
    { label: "TTS", tags: ["text-to-speech"] }
  ];
  var ALL = "All";
  function chipsAfter(ticked, pressed) {
    if (pressed === ALL) {
      return [];
    }
    return ticked.includes(pressed) ? ticked.filter((one) => one !== pressed) : [...ticked, pressed];
  }
  var LIMIT = 100;
  function searchPaths(q, sort, ticked) {
    const query = new URLSearchParams();
    if (q !== "") {
      query.set("q", q);
    }
    query.set("filter", "gguf");
    query.set("sort", sort);
    query.set("direction", "-1");
    query.set("limit", String(LIMIT));
    query.set("full", "true");
    const tags = CHIPS.filter((chip) => ticked.includes(chip.label)).flatMap((chip) => chip.tags);
    const base = `/admin/hf/search?${query.toString()}`;
    return tags.length === 0 ? [base] : tags.map((tag) => `${base}&pipeline_tag=${encodeURIComponent(tag)}`);
  }
  function at3(value, key) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value[key] : void 0;
  }
  function count(value) {
    return typeof value === "number" && Number.isInteger(value) && value >= 0 ? value : null;
  }
  function dateText(value) {
    if (typeof value !== "string" || value === "") {
      return null;
    }
    const time = Date.parse(value);
    return Number.isNaN(time) ? null : new Date(time).toISOString().slice(0, 10);
  }
  function compact(value) {
    return value === null ? null : new Intl.NumberFormat("en", { notation: "compact", maximumFractionDigits: 1 }).format(value);
  }
  function readResult(value) {
    const raw = at3(value, "id") ?? at3(value, "modelId");
    const pair = typeof raw === "string" ? /^([^/]+)\/([^/]+)$/.exec(raw) : null;
    if (pair === null || !named(pair[1]) || !named(pair[2])) {
      return void 0;
    }
    return {
      id: pair[0],
      owner: pair[1],
      name: pair[2],
      likes: count(at3(value, "likes")),
      downloads: count(at3(value, "downloads")),
      updated: dateText(at3(value, "lastModified"))
    };
  }
  function mergeResults(answers) {
    const seen = /* @__PURE__ */ new Set();
    const results = [];
    for (const answer of answers) {
      if (!Array.isArray(answer)) {
        continue;
      }
      for (const item of answer) {
        const result = readResult(item);
        if (result !== void 0 && !seen.has(result.id.toLowerCase())) {
          seen.add(result.id.toLowerCase());
          results.push(result);
        }
      }
    }
    return results;
  }
  function downloadedRepos(rows) {
    const repos = /* @__PURE__ */ new Set();
    for (const row of rows) {
      if (row.downloaded && row.repo !== null) {
        const colon = row.repo.lastIndexOf(":");
        repos.add((colon >= 0 ? row.repo.slice(0, colon) : row.repo).toLowerCase());
      }
    }
    return repos;
  }
  function headText(head) {
    if (head.searching) {
      return "Searching Hugging Face…";
    }
    if (head.fit !== null) {
      return head.fit.checking ? `Checking sizes… ${head.fit.shown} of ${head.count} so far` : `${head.fit.shown} of ${head.count} fit this machine`;
    }
    if (head.capped) {
      return `Top ${head.count} results`;
    }
    return `${head.count} ${head.count === 1 ? "result" : "results"}`;
  }
  var OWN_MARK = "icons/runvil-icon.png";
  function pictureSource(owner, failed2) {
    return failed2.has(owner) ? OWN_MARK : avatarUrl(owner);
  }
  function avatarUrl(owner) {
    return `https://huggingface.co/api/avatars/${encodeURIComponent(owner)}`;
  }

  // src/screens/discover/fit.ts
  var GUESS_PER_BILLION = 6e8;
  function guessBytes(name) {
    const found = /(?:^|[^A-Za-z0-9.])(\d+(?:\.\d+)?)B(?![A-Za-z0-9])/i.exec(name);
    const billions = found === null ? Number.NaN : Number(found[1]);
    return Number.isFinite(billions) && billions > 0 ? billions * GUESS_PER_BILLION : null;
  }
  function sizeOf(file) {
    for (const size2 of [at3(file, "size"), at3(at3(file, "lfs"), "size")]) {
      if (typeof size2 === "number" && Number.isFinite(size2) && size2 >= 0) {
        return size2;
      }
    }
    return void 0;
  }
  function smallestVersion(page) {
    const files = at3(page, "siblings");
    if (!Array.isArray(files)) {
      return null;
    }
    const byLabel = /* @__PURE__ */ new Map();
    for (const file of files) {
      const path = at3(file, "rfilename");
      const size2 = sizeOf(file);
      if (typeof path === "string" && size2 !== void 0 && isModelFile(path)) {
        const label = fileLabel(path).toLowerCase();
        byLabel.set(label, (byLabel.get(label) ?? 0) + size2);
      }
    }
    return byLabel.size === 0 ? null : Math.min(...byLabel.values());
  }
  function hiddenByFit(name, smallest, memory2) {
    const total = memory2.card?.total;
    if (total === null || total === void 0) {
      return false;
    }
    const size2 = smallest === void 0 ? guessBytes(name) : smallest;
    return size2 !== null && size2 * OVERHEAD > total;
  }
  function recommended(versions, memory2) {
    const card = memory2.card;
    if (card === null || card === void 0) {
      return null;
    }
    for (const room of [card.free, card.total]) {
      if (room === null) {
        continue;
      }
      let best = null;
      versions.forEach((version, index) => {
        const bestSize = best === null ? -1 : versions[best]?.sizeBytes ?? -1;
        if (version.sizeBytes * OVERHEAD < room && version.sizeBytes > bestSize) {
          best = index;
        }
      });
      if (best !== null) {
        return best;
      }
    }
    return null;
  }

  // src/screens/discover/versions.ts
  function size(value) {
    return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : void 0;
  }
  function readVersions(value) {
    const rows = at3(value, "versions");
    if (!Array.isArray(rows)) {
      return void 0;
    }
    const versions = [];
    for (const row of rows) {
      const quant = at3(row, "quant");
      const sizeBytes = size(at3(row, "size_bytes"));
      if (typeof quant !== "string" || quant === "" || sizeBytes === void 0) {
        continue;
      }
      const file = at3(row, "file");
      versions.push({
        file: typeof file === "string" ? file : "",
        quant,
        sizeBytes,
        downloadBytes: size(at3(row, "download_bytes")) ?? sizeBytes,
        downloaded: at3(row, "downloaded") === true
      });
    }
    return versions.sort((a, b) => a.sizeBytes - b.sizeBytes);
  }
  var MIB = 1024 ** 2;
  var GIB2 = 1024 ** 3;
  function sizeText(bytes) {
    return bytes < GIB2 ? `${Math.round(bytes / MIB)} MiB` : `${(bytes / GIB2).toFixed(1)} GiB`;
  }
  function partsText(file) {
    const found = /-00001-of-(\d{5})\.gguf$/i.exec(file);
    const parts2 = found === null ? 0 : Number(found[1]);
    return parts2 >= 2 ? `${parts2} parts` : null;
  }
  function actionFor(version, job, starting, diskFree2, cancelling = false) {
    if (job !== void 0) {
      return { kind: "progress", percent: percentOf(job.fraction), cancel: job.id, cancelling };
    }
    if (version.downloaded) {
      return { kind: "downloaded" };
    }
    if (diskFree2 !== void 0 && version.downloadBytes > diskFree2) {
      return { kind: "no-disk" };
    }
    return { kind: "download", busy: starting };
  }
  function tableView(repo, versions, inputs) {
    const best = recommended(versions, inputs.memory);
    const rows = versions.map((version, index) => {
      const source = `${repo}:${version.quant}`;
      const job = runningFor(inputs.jobs, source);
      return {
        source,
        quant: version.quant,
        recommended: index === best,
        parts: partsText(version.file),
        size: sizeText(version.sizeBytes),
        fit: fitFor(version.sizeBytes, inputs.memory) ?? null,
        action: actionFor(
          version,
          job,
          inputs.starting.includes(source.toLowerCase()),
          inputs.diskFree,
          job?.id !== null && job?.id !== void 0 && inputs.cancelling.includes(job.id)
        )
      };
    });
    const shown2 = inputs.fitsOnly ? rows.filter((row) => row.fit?.label !== "Too large") : rows;
    return { rows: shown2, hidden: rows.length - shown2.length };
  }

  // src/screens/discover/controller.ts
  var TYPE_WAIT_MS = 300;
  var CLICK_WAIT_MS = 150;
  var AT_A_TIME = 6;
  var NAME_MAX2 = 30;
  var NO_MATCH = "No GGUF models match that search.";
  function openDiscover(sources, show) {
    let open = true;
    let box = "";
    let sort = "downloads";
    let chips = [];
    let fitsOnly = false;
    let round = 0;
    let searching = true;
    let results = [];
    let capped = false;
    let note = null;
    let selected = null;
    let waiting;
    let searchRun;
    let probeRun;
    const pages = /* @__PURE__ */ new Map();
    const pageValues = /* @__PURE__ */ new Map();
    const smallest = /* @__PURE__ */ new Map();
    const versions = /* @__PURE__ */ new Map();
    let running = /* @__PURE__ */ new Set();
    const stops = [];
    const key = (id) => id.toLowerCase();
    function page(result) {
      const known = pages.get(key(result.id));
      if (known !== void 0) {
        return known;
      }
      const asked2 = sources.model(result.owner, result.name).then((value) => {
        if (value === void 0) {
          pages.delete(key(result.id));
        } else {
          pageValues.set(key(result.id), value);
        }
        return value;
      });
      pages.set(key(result.id), asked2);
      return asked2;
    }
    function askVersions(result) {
      const id = key(result.id);
      if (versions.get(id)?.kind !== "ok") {
        versions.set(id, { kind: "loading" });
      }
      void sources.versions(result.owner, result.name).then((value) => {
        const read2 = readVersions(value);
        const before = versions.get(id);
        if (read2 !== void 0) {
          versions.set(id, { kind: "ok", versions: read2 });
        } else if (before?.kind !== "ok") {
          versions.set(id, { kind: "failed" });
        }
        update();
      });
    }
    const shownResults = () => fitsOnly ? results.filter((one) => !hiddenByFit(one.name, smallest.get(key(one.id)), sources.memory.now())) : results;
    function update() {
      if (!open) {
        return;
      }
      const shown2 = shownResults();
      if (selected === null || !shown2.some((one) => one.id === selected)) {
        selected = shown2[0]?.id ?? null;
      }
      const chosen = shown2.find((one) => one.id === selected);
      if (chosen !== void 0 && !versions.has(key(chosen.id))) {
        askVersions(chosen);
        void page(chosen).then(update);
      }
      const mine = downloadedRepos(sources.library.now().rows);
      const checking = results.some((one) => !smallest.has(key(one.id)));
      show({
        sort,
        chips,
        fitsOnly,
        head: headText({ searching, count: results.length, capped, fit: fitsOnly && !searching ? { shown: shown2.length, checking } : null }),
        list: searching || note === null && results.length > 0 ? { kind: "rows", rows: searching ? [] : shown2.map((one) => row(one, mine)) } : { kind: "note", text: note ?? NO_MATCH },
        details: searching || chosen === void 0 ? null : details(chosen, mine)
      });
    }
    function row(result, mine) {
      const characters = Array.from(result.name);
      return {
        id: result.id,
        owner: result.owner,
        name: result.name,
        text: characters.length > NAME_MAX2 ? `${characters.slice(0, NAME_MAX2).join("")}…` : result.name,
        downloaded: mine.has(key(result.id)),
        likes: result.likes === null ? null : String(result.likes),
        downloads: compact(result.downloads),
        updated: result.updated,
        selected: result.id === selected
      };
    }
    function details(result, mine) {
      const value = pageValues.get(key(result.id));
      const fresh = value === void 0 ? void 0 : readResult(value);
      const tags = at3(value, "tags");
      const state2 = versions.get(key(result.id)) ?? { kind: "loading" };
      const downloads2 = sources.downloads.now();
      let shown2;
      if (state2.kind === "ok") {
        shown2 = state2.versions.length === 0 ? { kind: "none" } : {
          kind: "table",
          ...tableView(result.id, state2.versions, {
            memory: sources.memory.now(),
            fitsOnly,
            jobs: downloads2.rows,
            starting: downloads2.starting,
            cancelling: downloads2.cancelling,
            diskFree: sources.diskFree.now()
          })
        };
      } else {
        shown2 = state2;
      }
      return {
        id: result.id,
        owner: result.owner,
        name: result.name,
        downloaded: mine.has(key(result.id)),
        downloads: compact(fresh?.downloads ?? result.downloads),
        likes: (fresh?.likes ?? result.likes)?.toString() ?? null,
        updated: fresh?.updated ?? result.updated,
        tags: Array.isArray(tags) ? tags.filter((tag) => typeof tag === "string").slice(0, 14) : [],
        versions: shown2
      };
    }
    async function run() {
      round += 1;
      const mine = round;
      stopProbe();
      searchRun?.abort();
      const signal = new AbortController();
      searchRun = signal;
      searching = true;
      update();
      const input = parseInput(box);
      let found = [];
      let failed2 = null;
      let full = false;
      if (input.kind === "repo") {
        const result = { id: `${input.owner}/${input.name}`, owner: input.owner, name: input.name, likes: null, downloads: null, updated: null };
        const value = await page(result);
        const read2 = readResult(value);
        found = read2 === void 0 ? [] : [read2];
      } else {
        const answers = await Promise.all(searchPaths(input.q, sort, chips).map((path) => sources.search(path, signal.signal)));
        const bad = answers.find((answer) => !answer.ok);
        if (bad !== void 0 && !bad.ok) {
          failed2 = bad.message ?? "";
        } else {
          const values = answers.map((answer) => answer.ok ? answer.value : void 0);
          found = mergeResults(values);
          full = values.some((value) => Array.isArray(value) && value.length >= LIMIT);
        }
      }
      if (!open || mine !== round) {
        return;
      }
      searching = false;
      results = found;
      capped = full;
      note = failed2;
      probe();
      update();
    }
    function stopProbe() {
      probeRun?.abort();
      probeRun = void 0;
    }
    function probe() {
      stopProbe();
      if (!fitsOnly || !open) {
        return;
      }
      const run2 = new AbortController();
      probeRun = run2;
      const queue = results.filter((one) => !smallest.has(key(one.id)));
      const worker = async () => {
        for (let next = queue.shift(); next !== void 0 && !run2.signal.aborted; next = queue.shift()) {
          const known = pageValues.get(key(next.id));
          const value = known ?? await sources.model(next.owner, next.name, run2.signal);
          if (run2.signal.aborted) {
            return;
          }
          if (value !== void 0) {
            pageValues.set(key(next.id), value);
          }
          smallest.set(key(next.id), smallestVersion(value));
          update();
        }
      };
      for (let at5 = 0; at5 < AT_A_TIME; at5 += 1) {
        void worker();
      }
    }
    function downloadsChanged(now) {
      const next = new Set(now.rows.filter((one) => one.status === "running").map((one) => key(one.source)));
      for (const source of running) {
        if (!next.has(source)) {
          const repo = source.slice(0, source.lastIndexOf(":"));
          const result = results.find((one) => key(one.id) === repo);
          if (result !== void 0 && versions.has(repo)) {
            askVersions(result);
          }
        }
      }
      running = next;
      update();
    }
    const search2 = () => {
      waiting?.();
      waiting = void 0;
      void run();
    };
    const searchSoon = (ms) => {
      waiting?.();
      waiting = sources.later(search2, ms);
    };
    stops.push(sources.library.watch(update), sources.memory.watch(update), sources.diskFree.watch(update), sources.downloads.watch(downloadsChanged));
    search2();
    return {
      type(text5) {
        if (!open) {
          return;
        }
        box = text5;
        searchSoon(TYPE_WAIT_MS);
      },
      sort(value) {
        sort = value;
        if (open) {
          searchSoon(CLICK_WAIT_MS);
          update();
        }
      },
      chip(label) {
        chips = chipsAfter(chips, label);
        if (open) {
          searchSoon(CLICK_WAIT_MS);
          update();
        }
      },
      fits() {
        fitsOnly = !fitsOnly;
        probe();
        update();
      },
      choose(id) {
        selected = id;
        update();
      },
      download(source) {
        if (open) {
          sources.start(source);
        }
      },
      cancel(id) {
        if (open) {
          sources.cancel(id);
        }
      },
      stop() {
        open = false;
        waiting?.();
        waiting = void 0;
        stopProbe();
        searchRun?.abort();
        for (const stop of stops.splice(0)) {
          stop();
        }
      }
    };
  }

  // src/screens/discover/draw-list.ts
  var failed = /* @__PURE__ */ new Set();
  function avatar(owner, size2, className) {
    const box = element("span", className);
    const image = element("img", "rv-disc-avatar");
    image.alt = "";
    image.width = size2;
    image.height = size2;
    image.loading = "lazy";
    image.referrerPolicy = "no-referrer";
    const source = pictureSource(owner, failed);
    if (source === OWN_MARK) {
      box.classList.add("rv-disc-own");
    } else {
      image.addEventListener(
        "error",
        () => {
          failed.add(owner);
          image.src = OWN_MARK;
          box.classList.add("rv-disc-own");
        },
        { once: true }
      );
    }
    image.src = source;
    box.append(image);
    return box;
  }
  function rowElement(row, mark2, choose2) {
    const item = element("li", row.selected ? "rv-disc-row rv-selected" : "rv-disc-row");
    const pick = element("button", "rv-disc-pick");
    pick.type = "button";
    if (row.selected) {
      pick.setAttribute("aria-current", "true");
    }
    pick.addEventListener("click", () => choose2(row.id));
    const name = element("span", "rv-disc-name");
    const title = element("span", "rv-disc-title", row.text);
    if (row.text !== row.name) {
      title.title = row.name;
    }
    name.append(title);
    if (row.downloaded) {
      name.append(element("span", "rv-disc-have", "✓ Downloaded"));
    }
    const meta = element("span", "rv-disc-meta");
    meta.append(name, element("span", "rv-disc-owner", row.owner));
    const stats = element("span", "rv-disc-stats");
    const counts = element("span", "rv-disc-counts");
    if (row.likes !== null) {
      counts.append(element("span", "rv-disc-likes", `♥ ${row.likes}`));
    }
    if (row.downloads !== null) {
      counts.append(element("span", "rv-disc-downloads", `↓ ${row.downloads}`));
    }
    stats.append(counts, element("span", "rv-disc-updated", row.updated ?? ""));
    pick.append(mark2, meta, stats);
    item.append(pick);
    return item;
  }
  function drawList(host, choose2) {
    const head = element("div", "rv-disc-head");
    head.setAttribute("role", "status");
    const rows = element("ul", "rv-disc-rows");
    const note = element("p", "rv-disc-empty");
    host.append(head, rows, note);
    let drawn = "";
    const marks = /* @__PURE__ */ new Map();
    const markOf = (row) => {
      const known = marks.get(row.id);
      if (known !== void 0) {
        return known;
      }
      const made = avatar(row.owner, 40, "rv-disc-mark");
      marks.set(row.id, made);
      return made;
    };
    return (view) => {
      if (head.textContent !== view.head) {
        head.textContent = view.head;
      }
      const shown2 = view.list.kind === "rows" ? view.list.rows : [];
      note.hidden = view.list.kind !== "note";
      note.textContent = view.list.kind === "note" ? view.list.text : "";
      head.hidden = view.list.kind === "note";
      const text5 = JSON.stringify(shown2);
      if (text5 !== drawn) {
        drawn = text5;
        const ids = new Set(shown2.map((row) => row.id));
        for (const id of [...marks.keys()].filter((one) => !ids.has(one))) {
          marks.delete(id);
        }
        rows.replaceChildren(...shown2.map((row) => rowElement(row, markOf(row), choose2)));
      }
    };
  }

  // src/screens/discover/draw-details.ts
  var NOTES = {
    loading: "Loading quant sizes…",
    none: "No GGUF files listed in this repo.",
    failed: "Could not load quant sizes for this repo."
  };
  function text3(shown2, words) {
    if (shown2.textContent !== words) {
      shown2.textContent = words;
    }
  }
  function actionContents(action, source, act) {
    if (action.kind === "progress") {
      const box = element("span", "rv-q-progress");
      const bar = element("progress", "rv-q-bar");
      bar.max = 100;
      bar.value = action.percent;
      box.append(bar, element("span", "rv-q-pct", `${action.percent}%`));
      if (action.cancel !== null) {
        const id = action.cancel;
        const cancel = element("button", "rv-q-cancel", "✕");
        cancel.type = "button";
        cancel.disabled = action.cancelling;
        cancel.title = "Cancel";
        cancel.setAttribute("aria-label", "Cancel the download");
        cancel.addEventListener("click", () => {
          cancel.disabled = true;
          act.cancel(id);
        });
        box.append(cancel);
      }
      return box;
    }
    if (action.kind === "downloaded") {
      return element("span", "rv-disc-have", "✓ Downloaded");
    }
    if (action.kind === "no-disk") {
      const full = element("span", "rv-q-nodisk", "No disk space");
      full.title = "Not enough free disk space";
      return full;
    }
    const button2 = element("button", "rv-q-download", "↓ Download");
    button2.type = "button";
    button2.disabled = action.busy;
    button2.addEventListener("click", () => act.download(source));
    return button2;
  }
  function versionRow(row, act) {
    const made = element("div", "rv-q-row");
    const name = element("span", "rv-q-name");
    const size2 = element("span", "rv-q-size");
    const fit = element("span", "rv-q-fit");
    const cell = element("span", "rv-q-action");
    made.append(name, size2, fit, cell);
    let nameShown = "";
    let actionShown = "";
    const set = (next) => {
      const nameText = JSON.stringify([next.quant, next.recommended, next.parts]);
      if (nameText !== nameShown) {
        nameShown = nameText;
        name.replaceChildren(element("span", "rv-q-quant", next.quant));
        if (next.recommended) {
          name.append(element("span", "rv-q-rec", "Recommended"));
        }
        if (next.parts !== null) {
          name.append(element("span", "rv-q-parts", next.parts));
        }
      }
      text3(size2, next.size);
      fit.hidden = next.fit === null;
      text3(fit, next.fit?.label ?? "");
      fit.className = next.fit === null ? "rv-q-fit" : `rv-q-fit rv-q-fit-${next.fit.tone}`;
      const action = next.action;
      const bar = cell.querySelector("progress");
      const pct = cell.querySelector(".rv-q-pct");
      const progressKey = action.kind === "progress" ? `progress ${action.cancel} ${action.cancelling}` : "";
      if (action.kind === "progress" && actionShown === progressKey && bar !== null && pct !== null) {
        bar.value = action.percent;
        text3(pct, `${action.percent}%`);
      } else {
        const actionText = action.kind === "progress" ? progressKey : JSON.stringify(action);
        if (actionText !== actionShown) {
          actionShown = actionText;
          cell.replaceChildren(actionContents(action, next.source, act));
        }
      }
    };
    set(row);
    return { element: made, set };
  }
  function drawDetails(host, act) {
    let repo = null;
    let headShown = "";
    const head = element("div", "rv-disc-d-head");
    const specs = element("div", "rv-disc-specs");
    const tags = element("div", "rv-disc-tags");
    const section = element("h3", "rv-q-title");
    const hiddenNote = element("span", "rv-q-hidden");
    const note = element("p", "rv-disc-note");
    const table = element("div", "rv-q-table");
    const rows = /* @__PURE__ */ new Map();
    const tableHead = element("div", "rv-q-row rv-q-head");
    for (const label of ["Quant", "Size", "Fit", "Actions"]) {
      tableHead.append(element("span", "", label));
    }
    const showVersions = (versions) => {
      note.hidden = versions.kind === "table";
      table.hidden = versions.kind !== "table";
      section.hidden = versions.kind !== "table";
      if (versions.kind !== "table") {
        text3(note, NOTES[versions.kind]);
        return;
      }
      hiddenNote.hidden = versions.hidden === 0;
      text3(hiddenNote, versions.hidden === 0 ? "" : `${versions.hidden} too large, hidden`);
      const elements = [tableHead];
      const keep = /* @__PURE__ */ new Set();
      for (const row of versions.rows) {
        keep.add(row.source);
        const known = rows.get(row.source);
        if (known === void 0) {
          const made = versionRow(row, act);
          rows.set(row.source, made);
          elements.push(made.element);
        } else {
          known.set(row);
          elements.push(known.element);
        }
      }
      for (const source of [...rows.keys()].filter((one) => !keep.has(one))) {
        rows.delete(source);
      }
      if (elements.some((one, index) => table.children[index] !== one) || table.children.length !== elements.length) {
        table.replaceChildren(...elements);
      }
    };
    return (view) => {
      if (view === null) {
        repo = null;
        host.replaceChildren();
        return;
      }
      if (view.id !== repo) {
        repo = view.id;
        rows.clear();
        table.replaceChildren();
        const names = element("div", "rv-disc-d-names");
        names.append(element("h2", "rv-disc-d-title", view.name), element("div", "rv-disc-d-owner", view.owner));
        head.replaceChildren(avatar(view.owner, 46, "rv-disc-d-mark"), names);
        section.replaceChildren("Available GGUF quantizations", hiddenNote);
        host.replaceChildren(head, specs, tags, section, note, table);
        headShown = "";
      }
      const headText2 = JSON.stringify([view.downloaded, view.downloads, view.likes, view.updated, view.tags]);
      if (headText2 !== headShown) {
        headShown = headText2;
        const shown2 = [];
        if (view.downloaded) {
          shown2.push(element("span", "rv-disc-spec rv-disc-spec-have", "✓ Already downloaded"));
        }
        for (const [value, words] of [
          [view.downloads, " downloads"],
          [view.likes, " likes"]
        ]) {
          if (value !== null) {
            const spec = element("span", "rv-disc-spec");
            spec.append(element("b", "", value), words);
            shown2.push(spec);
          }
        }
        if (view.updated !== null) {
          const spec = element("span", "rv-disc-spec", "updated ");
          spec.append(element("b", "", view.updated));
          shown2.push(spec);
        }
        specs.replaceChildren(...shown2);
        tags.replaceChildren(...view.tags.map((tag) => element("span", "rv-disc-tag", tag)));
        tags.hidden = view.tags.length === 0;
      }
      showVersions(view.versions);
    };
  }

  // src/screens/discover/draw.ts
  var ONLY_GGUF = "Only GGUF runs on the Gateway today";
  async function quiet(path, signal) {
    const answer = await send("GET", path, null, signal);
    if (answer !== void 0 && (answer.status === 0 || answer.status === 401)) {
      report(answer);
      return void 0;
    }
    return jsonOf(answer);
  }
  async function search(path, signal) {
    const answer = await send("GET", path, null, signal);
    if (answer === void 0 || answer.status === 0 || answer.status === 401) {
      report(answer);
      return { ok: false, message: null };
    }
    const value = jsonOf(answer);
    if (value !== void 0) {
      return { ok: true, value };
    }
    return { ok: false, message: envelopeMessage(parsed(answer.body)) ?? unreadable(answer.status) };
  }
  var repoPath = (owner, name) => `/admin/hf/model/${encodeURIComponent(owner)}/${encodeURIComponent(name)}`;
  function select(className, label, options) {
    const made = element("select", className);
    made.setAttribute("aria-label", label);
    for (const option of options) {
      const item = element("option", "", option.label);
      item.value = option.value;
      item.disabled = option.disabled === true;
      made.append(item);
    }
    return made;
  }
  function controls(host, act) {
    const top = element("div", "rv-disc-top");
    const box = element("label", "rv-disc-search");
    const input = element("input", "");
    input.type = "search";
    input.placeholder = "Search models, or paste a Hugging Face URL or user/repo";
    input.setAttribute("aria-label", "Search Hugging Face");
    input.autocomplete = "off";
    input.addEventListener("input", () => act()?.type(input.value));
    box.append(input);
    top.append(box);
    const sub = element("div", "rv-disc-sub");
    const format = select("rv-disc-select rv-disc-format", "Format", [
      { label: "GGUF", value: "gguf" },
      { label: "MLX", value: "mlx", disabled: true },
      { label: "ONNX", value: "onnx", disabled: true },
      { label: "Safetensors", value: "safetensors", disabled: true }
    ]);
    format.title = ONLY_GGUF;
    const sort = select("rv-disc-select rv-disc-sort", "Sort", SORTS);
    sort.addEventListener("change", () => act()?.sort(sort.value));
    const fits = element("button", "rv-disc-fits", "Fits my machine");
    fits.type = "button";
    fits.title = "Hide models too large for this machine";
    fits.addEventListener("click", () => act()?.fits());
    const chips = element("div", "rv-disc-chips");
    chips.setAttribute("role", "group");
    chips.setAttribute("aria-label", "Types");
    const buttons = /* @__PURE__ */ new Map();
    for (const label of [ALL, ...CHIPS.map((chip) => chip.label)]) {
      const chip = element("button", "rv-disc-chip", label);
      chip.type = "button";
      chip.addEventListener("click", () => act()?.chip(label));
      buttons.set(label, chip);
      chips.append(chip);
    }
    sub.append(format, sort, fits, chips);
    host.append(top, sub);
    return (view) => {
      sort.value = view.sort;
      fits.classList.toggle("rv-on", view.fitsOnly);
      fits.setAttribute("aria-pressed", String(view.fitsOnly));
      for (const [label, chip] of buttons) {
        const on = label === ALL ? view.chips.length === 0 : view.chips.includes(label);
        chip.classList.toggle("rv-on", on);
        chip.setAttribute("aria-pressed", String(on));
      }
    };
  }
  function draw2(host) {
    const top = element("div", "rv-disc-controls");
    const list = element("div", "rv-disc-list");
    list.setAttribute("aria-label", "Hugging Face models");
    const details = element("div", "rv-disc-details");
    const split = element("div", "rv-disc-split");
    split.append(list, details);
    host.append(top, split);
    let screen;
    const showControls = controls(top, () => screen);
    const showList = drawList(list, (id) => screen?.choose(id));
    const showDetails = drawDetails(details, {
      download: (source) => screen?.download(source),
      cancel: (id) => screen?.cancel(id)
    });
    screen = openDiscover(
      {
        library,
        memory,
        diskFree,
        downloads,
        start: (source) => void downloads.start(source),
        cancel: (id) => void downloads.cancel(id),
        search,
        model: (owner, name, signal) => quiet(repoPath(owner, name), signal),
        versions: (owner, name) => quiet(`${repoPath(owner, name)}/versions`),
        later(run, ms) {
          const timer = setTimeout(run, ms);
          return () => clearTimeout(timer);
        }
      },
      (view) => {
        showControls(view);
        showList(view);
        showDetails(view.details);
      }
    );
    return () => screen?.stop();
  }

  // src/screens/discover/register.ts
  registerScreen({
    hash: "#/discover",
    title: "Add a model",
    back: "#/local",
    modes: ["browser", "panel"],
    render: draw2
  });

  // src/services/loads.ts
  var PROGRESS_EVERY_MS = 700;
  var REFRESH_WAIT_MS = 1e4;
  var ACTIVE = /* @__PURE__ */ new Set(["loading", "downloading"]);
  function at4(value, key) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value[key] : void 0;
  }
  function readProgress(value) {
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return void 0;
    }
    const phase = at4(value, "phase");
    const fraction = at4(value, "fraction");
    const error = at4(value, "error");
    return {
      phase: typeof phase === "string" ? phase : "loading",
      fraction: typeof fraction === "number" && Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : null,
      error: typeof error === "string" ? error : null
    };
  }
  function shownProgress(last, read2) {
    let fraction = read2.phase === "ready" ? 1 : ACTIVE.has(read2.phase) ? read2.fraction : null;
    if (last !== null && last.phase === read2.phase && last.fraction !== null && (fraction === null || fraction < last.fraction)) {
      fraction = last.fraction;
    }
    return { phase: read2.phase, fraction };
  }
  function readEvicted(value) {
    const evicted = at4(value, "evicted");
    return Array.isArray(evicted) ? evicted.filter((name) => typeof name === "string" && name !== "") : [];
  }
  function readFreed(value) {
    const freed = at4(value, "freed_bytes");
    return typeof freed === "number" && Number.isFinite(freed) && freed >= 0 ? freed : void 0;
  }
  function gbText(bytes) {
    const gb = bytes / 1e9;
    return `${gb < 100 ? gb.toFixed(1) : Math.round(gb).toString()} GB`;
  }
  function removedText(title, freed) {
    return `Removed ${title}: ${gbText(freed)} freed`;
  }
  function previewBody(repo) {
    const colon = repo?.lastIndexOf(":") ?? -1;
    if (repo === null || colon <= 0 || colon === repo.length - 1) {
      return null;
    }
    return JSON.stringify({ repo: repo.slice(0, colon), version: repo.slice(colon + 1) });
  }
  function isEnvelope(answer) {
    try {
      return typeof at4(at4(JSON.parse(answer.body), "error"), "message") === "string";
    } catch {
      return false;
    }
  }
  function gaveUp(answer) {
    return answer !== void 0 && (answer.status === 0 || answer.status >= 500 && !isEnvelope(answer));
  }
  function loadsStore(deps) {
    let pending = {};
    let watching = false;
    const jobs = /* @__PURE__ */ new Map();
    const followers = /* @__PURE__ */ new Map();
    const made = makeStore({}, () => {
      watching = true;
      for (const name of jobs.keys()) {
        follow(name);
      }
      return () => {
        watching = false;
        for (const stop of followers.values()) {
          stop();
        }
        followers.clear();
      };
    });
    const put = (name, one) => {
      const next = { ...pending };
      if (one === void 0) {
        delete next[name];
      } else {
        next[name] = one;
      }
      pending = next;
      made.set(pending);
    };
    const body = (name) => JSON.stringify({ model: name });
    const refresh = () => deps.limit(deps.refreshed(), REFRESH_WAIT_MS);
    function progressed(name, answer) {
      const job = jobs.get(name);
      if (job === void 0) {
        return;
      }
      const good = answer !== void 0 && answer.status >= 200 && answer.status < 300;
      const value = good || answer?.status === 401 || !job.errorShown ? deps.report(answer) : void 0;
      if (answer !== void 0 && !good) {
        job.errorShown = true;
      }
      const read2 = readProgress(value);
      const now = pending[name];
      if (read2 === void 0 || now?.kind !== "load") {
        return;
      }
      put(name, { ...now, progress: shownProgress(now.progress, read2) });
      job.seenActive ||= ACTIVE.has(read2.phase);
      if (!job.gaveUp) {
        return;
      }
      if (read2.phase === "ready") {
        job.end();
      } else if ((read2.phase === "failed" || read2.phase === "unloaded") && job.seenActive) {
        if (read2.phase === "failed" && read2.error !== null) {
          deps.notify("error", read2.error);
        }
        job.end();
      }
    }
    function follow(name) {
      if (!watching || followers.has(name)) {
        return;
      }
      const path = `/admin/load-progress?model=${encodeURIComponent(name)}`;
      followers.set(
        name,
        deps.every(PROGRESS_EVERY_MS, async () => progressed(name, await deps.send("GET", path, null)))
      );
    }
    const unfollow = (name) => {
      followers.get(name)?.();
      followers.delete(name);
    };
    return {
      ...made.store,
      async load(name) {
        if (pending[name] !== void 0) {
          return;
        }
        put(name, { kind: "load", progress: null, cancelling: false });
        let end = () => {
        };
        const ended = new Promise((done) => {
          end = done;
        });
        jobs.set(name, { gaveUp: false, seenActive: false, errorShown: false, end: () => end() });
        try {
          const sent = deps.send("POST", "/admin/load-model", body(name));
          follow(name);
          const answer = await sent;
          const job = jobs.get(name);
          if (gaveUp(answer) && job !== void 0) {
            job.gaveUp = true;
            await ended;
          } else {
            const evicted = readEvicted(deps.report(answer));
            if (evicted.length > 0) {
              deps.notify("success", `Unloaded ${evicted.join(", ")} to make room.`);
            }
          }
        } finally {
          jobs.delete(name);
          unfollow(name);
          await refresh();
          put(name, void 0);
        }
      },
      async unload(name) {
        const now = pending[name];
        if (now?.kind === "load") {
          if (now.cancelling) {
            return;
          }
          put(name, { ...now, cancelling: true });
          deps.report(await deps.send("POST", "/admin/unload-model", body(name)));
          const after = pending[name];
          if (after?.kind === "load") {
            put(name, { ...after, cancelling: false });
          }
          return;
        }
        if (now !== void 0) {
          return;
        }
        put(name, { kind: "unload" });
        try {
          deps.report(await deps.send("POST", "/admin/unload-model", body(name)));
        } finally {
          await refresh();
          put(name, void 0);
        }
      },
      async remove(name, title) {
        if (pending[name] !== void 0) {
          return;
        }
        put(name, { kind: "remove" });
        try {
          const answer = await deps.send("POST", "/admin/library/remove", body(name));
          const freed = readFreed(deps.report(answer));
          if (answer !== void 0 && answer.status >= 200 && answer.status < 300 && freed !== void 0) {
            deps.notify("success", removedText(title, freed));
          }
        } finally {
          await refresh();
          put(name, void 0);
        }
      }
    };
  }
  function within(work, ms) {
    return new Promise((done) => {
      const timer = setTimeout(done, ms);
      const finish = () => {
        clearTimeout(timer);
        done();
      };
      void work.then(finish, finish);
    });
  }
  var loads = loadsStore({
    send,
    report,
    every: (intervalMs, task) => every(intervalMs, task),
    async refreshed() {
      askAgain(SYSTEM);
      await library.refresh();
    },
    limit: within,
    notify
  });

  // src/screens/local/details.ts
  function readInfo(value) {
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return void 0;
    }
    const answer = value;
    const context = answer["native_context"];
    return {
      vision: answer["vision"] === true,
      context: typeof context === "number" && Number.isInteger(context) && context > 0 ? context : null
    };
  }
  function contextText(tokens) {
    return tokens === null || tokens <= 0 ? null : `${Math.max(1, Math.round(tokens / 1024))}k context`;
  }
  function sizeText2(bytes) {
    if (!Number.isFinite(bytes) || bytes < 0) {
      return null;
    }
    const gb = bytes / 1e9;
    return `${gb < 100 ? gb.toFixed(1) : Math.round(gb).toString()} GB`;
  }
  function progressText(progress) {
    const words = progress?.phase === "downloading" ? "Downloading…" : "Loading…";
    const shown2 = progress !== null && ["downloading", "loading", "ready"].includes(progress.phase);
    const fraction = shown2 ? progress.fraction : null;
    return fraction === null ? words : `${words} ${Math.floor(fraction * 100)}%`;
  }
  var NOT_REMOVED_HERE = "Stored outside the Gateway's models folder; not removed here.";
  var NO_REMOVAL = { frees: void 0, confirming: false };
  function button(row, pending) {
    if (pending?.kind === "load") {
      return { label: progressText(pending.progress), does: null };
    }
    if (row.state === "loading" || row.state === "downloading") {
      return { label: row.state === "downloading" ? "Downloading…" : "Loading…", does: null };
    }
    if (!row.downloaded) {
      return null;
    }
    const busy = pending !== void 0;
    return row.loaded ? { label: "✓ Loaded", does: busy ? null : "unload" } : { label: "Load", does: busy ? null : "load" };
  }
  function unloadButton(row, pending) {
    const loading = pending?.kind === "load" || row.state === "loading" || row.state === "downloading";
    if (!row.loaded && !loading) {
      return null;
    }
    const asked2 = pending?.kind === "unload" || pending?.kind === "remove" || pending?.kind === "load" && pending.cancelling;
    return { label: "Unload", does: asked2 ? null : "unload" };
  }
  function removeParts(row, pending, removal) {
    if (!row.removable) {
      return { remove: { label: "Remove from disk", does: null }, frees: null, removeNote: NOT_REMOVED_HERE, confirm: null };
    }
    const frees2 = removal.frees === void 0 ? null : sizeText2(removal.frees);
    const open = frees2 !== null && pending === void 0;
    return {
      // Pressed only once the number its question gives is known.
      remove: { label: "Remove from disk", does: open && !removal.confirming ? "remove" : null },
      frees: frees2 === null ? null : `Frees ${frees2}`,
      removeNote: null,
      confirm: open && removal.confirming ? `Remove ${row.title} ${row.quant} from disk? This frees ${frees2}.` : null
    };
  }
  function detailsView(row, info2, pending, memory2, removal = NO_REMOVAL) {
    const tags = [];
    if (info2?.vision === true) {
      tags.push("Vision");
    }
    const context = contextText(info2?.context ?? null);
    if (context !== null) {
      tags.push(context);
    }
    const size2 = row.downloaded ? row.sizeBytes : 0;
    return {
      name: row.name,
      title: row.title,
      author: row.author,
      tags,
      quant: row.quant,
      size: sizeText2(size2),
      fit: fitFor(size2, memory2) ?? null,
      button: button(row, pending),
      note: !row.downloaded && row.repo === null ? "File not found" : null,
      unload: unloadButton(row, pending),
      error: row.state === "failed" ? row.error : null,
      ...removeParts(row, pending, removal)
    };
  }

  // src/screens/local/list.ts
  var FILTERS = [
    { id: "all", label: "All" },
    { id: "downloaded", label: "Downloaded" },
    { id: "available", label: "Available" }
  ];
  function filtered(rows, filter) {
    if (filter === "all") {
      return rows;
    }
    return rows.filter((row) => row.downloaded === (filter === "downloaded"));
  }
  function countText(count2) {
    return `${count2} ${count2 === 1 ? "model" : "models"}`;
  }
  var TITLE_MAX = 30;
  function cut(title) {
    const characters = Array.from(title);
    return characters.length > TITLE_MAX ? { text: `${characters.slice(0, TITLE_MAX).join("")}…`, whole: title } : { text: title, whole: null };
  }
  function choose(rows, selected) {
    if (selected !== null && rows.some((row) => row.name === selected)) {
      return selected;
    }
    return rows[0]?.name ?? null;
  }
  function rowStatus(row, pending) {
    if (pending?.kind === "load") {
      return pending.progress?.phase === "downloading" ? "Downloading…" : "Loading…";
    }
    if (row.state === "loading") {
      return "Loading…";
    }
    return row.state === "downloading" ? "Downloading…" : null;
  }
  function rowViews(rows, selected, loads2) {
    return rows.map((row) => {
      const title = cut(row.title);
      return {
        name: row.name,
        text: title.text,
        whole: title.whole,
        author: row.author,
        loaded: row.loaded,
        status: rowStatus(row, loads2[row.name]),
        selected: row.name === selected
      };
    });
  }

  // src/screens/local/controller.ts
  function openLocal(sources, show) {
    let open = true;
    let filter = "all";
    let selected = null;
    let asked2 = null;
    let info2;
    let freesAsked = null;
    let removal = NO_REMOVAL;
    const stops = [];
    const update = () => {
      if (!open) {
        return;
      }
      const library2 = sources.library.now();
      const rows = filtered(library2.rows, filter);
      selected = choose(rows, selected);
      const loads2 = sources.loads.now();
      if (selected !== asked2) {
        ask(selected);
      }
      const row = rows.find((one) => one.name === selected);
      const key = row !== void 0 && row.downloaded && row.removable ? `${row.name} ${row.sizeBytes}` : null;
      if (key !== freesAsked) {
        askFrees(key, row);
      }
      show({
        known: library2.known,
        filter,
        count: countText(rows.length),
        rows: rowViews(rows, selected, loads2),
        details: row === void 0 ? null : detailsView(row, info2, loads2[row.name], sources.memory.now(), removal)
      });
    };
    function ask(name) {
      asked2 = name;
      info2 = void 0;
      if (name === null) {
        return;
      }
      void sources.info(name).then((answer) => {
        if (open && asked2 === name) {
          info2 = answer;
          update();
        }
      });
    }
    function askFrees(key, row) {
      freesAsked = key;
      removal = NO_REMOVAL;
      if (key === null || row === void 0) {
        return;
      }
      void sources.frees(row).then((frees2) => {
        if (open && freesAsked === key) {
          removal = { ...removal, frees: frees2 };
          update();
        }
      });
    }
    stops.push(sources.library.watch(update), sources.memory.watch(update), sources.loads.watch(update));
    return {
      filter(next) {
        filter = next;
        update();
      },
      choose(name) {
        if (name !== selected) {
          removal = { ...removal, confirming: false };
        }
        selected = name;
        update();
      },
      press(does) {
        if (!open || selected === null) {
          return;
        }
        const name = selected;
        const title = sources.library.now().rows.find((one) => one.name === name)?.title ?? name;
        switch (does) {
          case "load":
            sources.load(name);
            break;
          case "unload":
            sources.unload(name);
            break;
          case "confirm-remove":
            if (removal.confirming) {
              sources.remove(name, title);
            }
            removal = { ...removal, confirming: false };
            update();
            break;
          default:
            removal = { ...removal, confirming: does === "remove" };
            update();
        }
      },
      stop() {
        open = false;
        for (const stop of stops.splice(0)) {
          stop();
        }
      }
    };
  }

  // src/screens/local/draw-details.ts
  function showIf(shown2, visible) {
    shown2.hidden = !visible;
  }
  function liveButton(className, press) {
    const made = element("button", className);
    made.type = "button";
    let does = null;
    made.addEventListener("click", () => {
      if (does !== null) {
        press(does);
      }
    });
    return {
      element: made,
      set(button2) {
        showIf(made, button2 !== null);
        does = button2?.does ?? null;
        made.disabled = does === null;
        if (made.textContent !== (button2?.label ?? "")) {
          made.textContent = button2?.label ?? "";
        }
      }
    };
  }
  function text4(shown2, words) {
    if (shown2.textContent !== words) {
      shown2.textContent = words;
    }
  }
  function drawDetails2(host, press) {
    const head = element("div", "rv-local-d-head");
    const logo = element("span", "rv-local-d-logo");
    const image = element("img", "");
    image.src = "icons/runvil-icon.png";
    image.alt = "";
    image.width = 34;
    image.height = 34;
    logo.append(image);
    const names = element("div", "rv-local-d-names");
    const title = element("h2", "rv-local-d-title");
    const author = element("div", "rv-local-d-author");
    names.append(title, author);
    head.append(logo, names);
    const tags = element("div", "rv-local-tags");
    const quant = element("div", "rv-local-quant");
    const q = element("span", "rv-local-q");
    const size2 = element("span", "rv-local-size");
    const fit = element("span", "rv-fit");
    const action = liveButton("rv-local-action", press);
    const note = element("span", "rv-local-note");
    quant.append(q, size2, fit, action.element, note);
    const manage = element("div", "rv-local-manage");
    const unload = liveButton("rv-local-unload", press);
    const remove = liveButton("rv-local-remove", press);
    const frees2 = element("span", "rv-local-frees");
    const removeNote = element("span", "rv-local-note");
    manage.append(unload.element, remove.element, frees2, removeNote);
    const confirm = element("div", "rv-local-confirm");
    confirm.setAttribute("role", "alertdialog");
    const question = element("p", "rv-local-question");
    const yes = liveButton("rv-local-confirm-remove", press);
    const no = liveButton("rv-local-confirm-cancel", press);
    confirm.append(question, yes.element, no.element);
    const error = element("p", "rv-local-error");
    error.setAttribute("role", "status");
    const parts2 = [head, tags, quant, manage, confirm, error];
    let tagsShown = "";
    return (view) => {
      if (view === null) {
        host.replaceChildren();
        return;
      }
      if (host.firstChild !== head) {
        host.replaceChildren(...parts2);
      }
      text4(title, view.title);
      text4(author, view.author);
      const tagText = JSON.stringify(view.tags);
      if (tagText !== tagsShown) {
        tagsShown = tagText;
        tags.replaceChildren(
          ...view.tags.map((tag) => element("span", tag === "Vision" ? "rv-local-tag rv-vision" : "rv-local-tag", tag))
        );
      }
      showIf(tags, view.tags.length > 0);
      text4(q, view.quant);
      text4(size2, view.size ?? "—");
      showIf(fit, view.fit !== null);
      text4(fit, view.fit?.label ?? "");
      fit.className = view.fit === null ? "rv-fit" : `rv-fit rv-fit-${view.fit.tone}`;
      action.set(view.button);
      action.element.classList.toggle("rv-on", view.button?.does === "unload" || view.button?.label === "✓ Loaded");
      showIf(note, view.button === null && view.note !== null);
      text4(note, view.note ?? "");
      unload.set(view.unload);
      remove.set(view.remove);
      showIf(frees2, view.frees !== null);
      text4(frees2, view.frees ?? "");
      showIf(removeNote, view.removeNote !== null);
      text4(removeNote, view.removeNote ?? "");
      showIf(manage, view.unload !== null || view.remove !== null);
      showIf(confirm, view.confirm !== null);
      text4(question, view.confirm ?? "");
      yes.set(view.confirm === null ? null : { label: "Remove", does: "confirm-remove" });
      no.set(view.confirm === null ? null : { label: "Cancel", does: "cancel-remove" });
      showIf(error, view.error !== null);
      text4(error, view.error ?? "");
    };
  }

  // src/screens/local/draw-list.ts
  function mark() {
    const box = element("span", "rv-local-mark");
    const image = element("img", "");
    image.src = "icons/runvil-icon.png";
    image.alt = "";
    image.width = 28;
    image.height = 28;
    box.append(image);
    return box;
  }
  function rowElement2(row, actions) {
    const item = element("li", row.selected ? "rv-local-row rv-selected" : "rv-local-row");
    const pick = element("button", "rv-local-pick");
    pick.type = "button";
    if (row.selected) {
      pick.setAttribute("aria-current", "true");
    }
    pick.addEventListener("click", () => actions.choose(row.name));
    const name = element("span", "rv-local-name");
    const title = element("span", "rv-local-title", row.text);
    if (row.whole !== null) {
      title.title = row.whole;
    }
    name.append(title);
    if (row.loaded) {
      name.append(element("span", "rv-local-live", "● Loaded"));
    }
    if (row.status !== null) {
      name.append(element("span", "rv-local-status", row.status));
    }
    const meta = element("span", "rv-local-meta");
    meta.append(name, element("span", "rv-local-author", row.author));
    pick.append(mark(), meta);
    item.append(pick);
    return item;
  }
  function drawList2(controls2, host, actions) {
    const group = element("div", "rv-local-filters");
    group.setAttribute("role", "group");
    group.setAttribute("aria-label", "Show");
    const buttons = /* @__PURE__ */ new Map();
    for (const filter of FILTERS) {
      const button2 = element("button", "rv-local-filter", filter.label);
      button2.type = "button";
      button2.addEventListener("click", () => actions.filter(filter.id));
      buttons.set(filter.id, button2);
      group.append(button2);
    }
    controls2.append(group);
    const head = element("div", "rv-local-head");
    const count2 = element("span", "rv-local-count");
    head.append(count2);
    const rows = element("ul", "rv-local-rows");
    host.append(head, rows);
    let drawn = "";
    return (view) => {
      for (const [id, button2] of buttons) {
        button2.classList.toggle("rv-on", id === view.filter);
        button2.setAttribute("aria-pressed", String(id === view.filter));
      }
      count2.textContent = view.known ? view.count : "";
      const text5 = JSON.stringify(view.rows);
      if (text5 !== drawn) {
        drawn = text5;
        rows.replaceChildren(...view.rows.map((row) => rowElement2(row, actions)));
      }
    };
  }

  // src/screens/local/draw.ts
  async function info(name) {
    return readInfo(jsonOf(await send("GET", `/admin/model-info?model=${encodeURIComponent(name)}`, null)));
  }
  async function frees(row) {
    const body = previewBody(row.repo);
    if (body === null) {
      return row.sizeBytes;
    }
    return readFreed(jsonOf(await send("POST", "/admin/library/remove-preview", body))) ?? row.sizeBytes;
  }
  function draw3(host) {
    const controls2 = element("div", "rv-local-controls");
    const list = element("div", "rv-local-list");
    list.setAttribute("aria-label", "Models on this computer");
    const details = element("div", "rv-local-details");
    const split = element("div", "rv-local-split");
    split.append(list, details);
    host.append(controls2, split);
    let local;
    const showList = drawList2(controls2, list, {
      filter: (filter) => local?.filter(filter),
      choose: (name) => local?.choose(name)
    });
    const add = element("a", "rv-local-add", "＋ Add a model");
    add.href = "#/discover";
    controls2.append(add);
    const showDetails = drawDetails2(details, (does) => local?.press(does));
    local = openLocal(
      {
        library,
        memory,
        loads,
        load: (name) => void loads.load(name),
        unload: (name) => void loads.unload(name),
        remove: (name, title) => void loads.remove(name, title),
        info,
        frees
      },
      (view) => {
        showList(view);
        showDetails(view.details);
      }
    );
    return () => local?.stop();
  }

  // src/screens/local/register.ts
  registerScreen({
    hash: "#/local",
    title: "Local",
    menu: { label: "Local", icon: "▦" },
    modes: ["browser", "panel"],
    render: draw3
  });

  // src/core/bridge.ts
  var Bridge = class {
    pending = /* @__PURE__ */ new Map();
    next = 0;
    // Plain fields, not constructor parameter properties: the Node tests'
    // type check reaches this file and accepts only erasable syntax.
    origin;
    onRoute;
    /**
     * Listens to Workshop at `origin`; `onRoute` is told each `rv-context`'s
     * route. Call `start` to say the page is ready.
     */
    constructor(origin, onRoute) {
      this.origin = origin;
      this.onRoute = onRoute;
      window.addEventListener("message", (event) => this.receive(event));
    }
    /** Tells Workshop the page is ready (`rv-bridge-ready`). */
    start() {
      this.post({ type: "rv-bridge-ready" });
    }
    /** Makes one call through Workshop (`rv-api`); no time limit of its own. */
    call(method, path, body) {
      this.next += 1;
      const id = `rv-${this.next}`;
      return new Promise((done) => {
        this.pending.set(id, done);
        this.post({ type: "rv-api", id, method, path, body });
      });
    }
    /** Tells Workshop an action (`rv-action`, S-20.4); never answered. */
    action(action) {
      this.post({ type: "rv-action", action });
    }
    post(message) {
      window.parent.postMessage(message, this.origin);
    }
    receive(event) {
      if (event.origin !== this.origin || event.source !== window.parent || window.parent === window) {
        return;
      }
      const data = event.data;
      if (data === null || typeof data !== "object") {
        return;
      }
      const message = data;
      if (message["type"] === "rv-context") {
        const route = message["route"];
        this.onRoute(typeof route === "string" ? route : "");
      } else if (message["type"] === "rv-api-result") {
        this.result(message);
      }
    }
    result(message) {
      const id = message["id"];
      const done = typeof id === "string" ? this.pending.get(id) : void 0;
      if (done === void 0) {
        return;
      }
      this.pending.delete(id);
      const status = message["status"];
      const body = message["body"];
      const contentType = message["contentType"];
      done({
        status: typeof status === "number" && Number.isInteger(status) ? status : 0,
        body: typeof body === "string" ? body : "",
        contentType: typeof contentType === "string" ? contentType : null
      });
    }
  };

  // src/core/mode.ts
  function loopbackHost(host) {
    if (host === "localhost" || host === "[::1]") {
      return true;
    }
    const parts2 = host.split(".");
    return parts2.length === 4 && parts2[0] === "127" && parts2.every((part) => /^(0|[1-9][0-9]{0,2})$/.test(part) && Number(part) <= 255);
  }
  function loopbackOrigin(text5) {
    const afterScheme = text5.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "");
    if (afterScheme === text5 || /[/?#@\\]/.test(afterScheme)) {
      return null;
    }
    let url;
    try {
      url = new URL(text5);
    } catch {
      return null;
    }
    const good = (url.protocol === "http:" || url.protocol === "https:") && loopbackHost(url.hostname);
    return good ? url.origin : null;
  }
  function opened(search2) {
    const query = new URLSearchParams(search2);
    if (query.get("mode") !== "panel") {
      return { mode: "browser", bridge: null };
    }
    const bridge = query.get("bridge");
    return { mode: "panel", bridge: bridge === null ? null : loopbackOrigin(bridge) };
  }

  // src/core/router.ts
  var HOME = "#/local";
  function find(hash, context) {
    const screens2 = screensFor(context.mode);
    const screen = screens2.find((known) => known.hash === hash);
    if (screen !== void 0) {
      return { screen, hash };
    }
    return { screen: screens2.find((known) => known.hash === HOME), hash: HOME };
  }
  var Router = class {
    leave;
    current;
    // Plain fields, not constructor parameter properties: the Node tests'
    // type check reaches this file and accepts only erasable syntax.
    context;
    outlet;
    constructor(context, outlet) {
      this.context = context;
      this.outlet = outlet;
      window.addEventListener("hashchange", () => this.show(window.location.hash));
    }
    /** Shows the screen at `hash` (Workshop's `route`, or the address now). */
    show(hash) {
      const found = find(hash, this.context);
      if (window.location.hash !== found.hash) {
        history.replaceState(history.state, "", found.hash);
      }
      if (this.current === found.hash) {
        return;
      }
      this.current = found.hash;
      this.leave?.();
      this.leave = void 0;
      this.outlet.host.replaceChildren();
      this.outlet.shown(found.screen);
      const left = found.screen?.render(this.outlet.host, this.context);
      this.leave = typeof left === "function" ? left : void 0;
    }
  };

  // src/core/index.ts
  var WAITING = "Waiting for Workshop: the Gateway's data isn't available here.";
  function start() {
    const how = opened(window.location.search);
    const root = document.getElementById("app");
    if (root === null) {
      return;
    }
    document.documentElement.dataset["mode"] = how.mode;
    const context = { mode: how.mode };
    let router;
    if (how.mode === "browser") {
      connect("browser");
    } else if (how.bridge === null || window.parent === window) {
      setWaiting(WAITING);
    } else {
      const panel = new Bridge(how.bridge, (route) => router?.show(route));
      connect(
        "panel",
        (method, path, body) => panel.call(method, path, body),
        (action) => panel.action(action)
      );
      panel.start();
    }
    const frame = buildFrame(root, context);
    router = new Router(context, frame);
    router.show(window.location.hash);
    document.documentElement.dataset["ready"] = "true";
  }

  // src/main.ts
  start();
})();
