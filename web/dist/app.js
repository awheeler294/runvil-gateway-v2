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
  function element(tag, className, text3) {
    const made = document.createElement(tag);
    made.className = className;
    if (text3 !== void 0) {
      made.textContent = text3;
    }
    return made;
  }
  function titleBar(screenName, right) {
    const bar = element("header", "rv-titlebar");
    const mark2 = element("img", "rv-mark");
    mark2.src = "icons/runvil-icon.png";
    mark2.srcset = "icons/runvil-icon.png 1x, icons/runvil-icon@2x.png 2x";
    mark2.alt = "";
    mark2.width = 32;
    mark2.height = 32;
    const section = element("div", "rv-section");
    section.append(screenName);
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
    frame.append(titleBar(screenName, slots["titlebar.right"]), body);
    root.replaceChildren(frame);
    for (const slot of Object.keys(slots)) {
      mountParts(slot, slots[slot], context);
    }
    return {
      host,
      slot: (slot) => slots[slot],
      shown(screen) {
        screenName.textContent = screen?.title ?? "";
        for (const [hash, entry] of entries) {
          const active = screen?.hash === hash;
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
  function notify(kind, text3) {
    if (shown.notices.some((notice) => notice.kind === kind && notice.text === text3)) {
      return;
    }
    change({ ...shown, notices: [...shown.notices, { kind, text: text3 }] });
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
  function setAlert(text3) {
    change({ ...shown, alert: text3, unreachable: false });
  }
  function setWaiting(text3) {
    change({ ...shown, waiting: text3 });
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
  var SHARED_MS = 1e3;
  var asked = /* @__PURE__ */ new Map();
  async function fetched(method, path, body) {
    const init = { method, credentials: "same-origin", cache: "no-store" };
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
  function connect(opened2, bridge) {
    mode = opened2;
    transport = bridge ?? fetched;
    state = "live";
  }
  function live() {
    return state === "live";
  }
  function isJson(contentType) {
    const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
    return type === "application/json" || type.endsWith("+json");
  }
  function parsed(text3) {
    try {
      return JSON.parse(text3);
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
  async function send(method, path, body) {
    if (!path.startsWith("/admin/")) {
      throw new Error(`the page calls only /admin/ routes, not ${path}`);
    }
    if (state !== "live") {
      return void 0;
    }
    const answer = await transport(method, path, body);
    return state === "live" ? answer : void 0;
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
    let text3 = JSON.stringify(initial);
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
        if (nextText === text3) {
          return;
        }
        value = next;
        text3 = nextText;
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
    return (text3) => {
      value.textContent = text3;
    };
  }
  function hardwarePill(host, look, read2) {
    const set = pill(host, look);
    systemAnswers.watch((system) => {
      const text3 = system === void 0 ? void 0 : read2(system);
      if (text3 !== void 0) {
        set(text3);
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

  // src/parts/notices/draw.ts
  function line(className, role, text3) {
    const shown2 = element("div", `rv-notice ${className}`);
    shown2.setAttribute("role", role);
    shown2.append(element("span", "rv-notice-text", text3));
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
    const size = at(value, "size_bytes");
    return {
      name,
      title: title === "" ? name : title,
      author: text(at(value, "author"), ""),
      quant: text(at(value, "quant"), ""),
      repo: text(at(value, "repo"), null),
      downloaded: at(value, "downloaded") === true,
      sizeBytes: typeof size === "number" && Number.isFinite(size) && size > 0 ? size : 0,
      state: text(at(value, "state"), "unloaded"),
      error: text(at(value, "error"), null),
      loaded: at(value, "loaded") === true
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

  // src/services/loads.ts
  var PROGRESS_EVERY_MS = 700;
  var REFRESH_WAIT_MS = 1e4;
  var ACTIVE = /* @__PURE__ */ new Set(["loading", "downloading"]);
  function at2(value, key) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value[key] : void 0;
  }
  function readProgress(value) {
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return void 0;
    }
    const phase = at2(value, "phase");
    const fraction = at2(value, "fraction");
    const error = at2(value, "error");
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
    const evicted = at2(value, "evicted");
    return Array.isArray(evicted) ? evicted.filter((name) => typeof name === "string" && name !== "") : [];
  }
  function isEnvelope(answer) {
    try {
      return typeof at2(at2(JSON.parse(answer.body), "error"), "message") === "string";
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
  function sizeText(bytes) {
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
    const busy = pending?.kind === "unload";
    return row.loaded ? { label: "✓ Loaded", does: busy ? null : "unload" } : { label: "Load", does: busy ? null : "load" };
  }
  function unloadButton(row, pending) {
    const loading = pending?.kind === "load" || row.state === "loading" || row.state === "downloading";
    if (!row.loaded && !loading) {
      return null;
    }
    const asked2 = pending?.kind === "unload" || pending?.kind === "load" && pending.cancelling;
    return { label: "Unload", does: asked2 ? null : "unload" };
  }
  function detailsView(row, info2, pending, memory2) {
    const tags = [];
    if (info2?.vision === true) {
      tags.push("Vision");
    }
    const context = contextText(info2?.context ?? null);
    if (context !== null) {
      tags.push(context);
    }
    const size = row.downloaded ? row.sizeBytes : 0;
    return {
      name: row.name,
      title: row.title,
      author: row.author,
      tags,
      quant: row.quant,
      size: sizeText(size),
      fit: fitFor(size, memory2) ?? null,
      button: button(row, pending),
      note: !row.downloaded && row.repo === null ? "File not found" : null,
      unload: unloadButton(row, pending),
      error: row.state === "failed" ? row.error : null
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
  function countText(count) {
    return `${count} ${count === 1 ? "model" : "models"}`;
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
      show({
        known: library2.known,
        filter,
        count: countText(rows.length),
        rows: rowViews(rows, selected, loads2),
        details: row === void 0 ? null : detailsView(row, info2, loads2[row.name], sources.memory.now())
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
    stops.push(sources.library.watch(update), sources.memory.watch(update), sources.loads.watch(update));
    return {
      filter(next) {
        filter = next;
        update();
      },
      choose(name) {
        selected = name;
        update();
      },
      press(does) {
        if (!open || selected === null) {
          return;
        }
        if (does === "load") {
          sources.load(selected);
        } else {
          sources.unload(selected);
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
  function text2(shown2, words) {
    if (shown2.textContent !== words) {
      shown2.textContent = words;
    }
  }
  function drawDetails(host, press) {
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
    const size = element("span", "rv-local-size");
    const fit = element("span", "rv-fit");
    const action = liveButton("rv-local-action", press);
    const note = element("span", "rv-local-note");
    quant.append(q, size, fit, action.element, note);
    const manage = element("div", "rv-local-manage");
    const unload = liveButton("rv-local-unload", press);
    manage.append(unload.element);
    const error = element("p", "rv-local-error");
    error.setAttribute("role", "status");
    const parts2 = [head, tags, quant, manage, error];
    let tagsShown = "";
    return (view) => {
      if (view === null) {
        host.replaceChildren();
        return;
      }
      if (host.firstChild !== head) {
        host.replaceChildren(...parts2);
      }
      text2(title, view.title);
      text2(author, view.author);
      const tagText = JSON.stringify(view.tags);
      if (tagText !== tagsShown) {
        tagsShown = tagText;
        tags.replaceChildren(
          ...view.tags.map((tag) => element("span", tag === "Vision" ? "rv-local-tag rv-vision" : "rv-local-tag", tag))
        );
      }
      showIf(tags, view.tags.length > 0);
      text2(q, view.quant);
      text2(size, view.size ?? "—");
      showIf(fit, view.fit !== null);
      text2(fit, view.fit?.label ?? "");
      fit.className = view.fit === null ? "rv-fit" : `rv-fit rv-fit-${view.fit.tone}`;
      action.set(view.button);
      action.element.classList.toggle("rv-on", view.button?.does === "unload" || view.button?.label === "✓ Loaded");
      showIf(note, view.button === null && view.note !== null);
      text2(note, view.note ?? "");
      unload.set(view.unload);
      showIf(manage, view.unload !== null);
      showIf(error, view.error !== null);
      text2(error, view.error ?? "");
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
  function rowElement(row, actions) {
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
  function drawList(controls, host, actions) {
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
    controls.append(group);
    const head = element("div", "rv-local-head");
    const count = element("span", "rv-local-count");
    head.append(count);
    const rows = element("ul", "rv-local-rows");
    host.append(head, rows);
    let drawn = "";
    return (view) => {
      for (const [id, button2] of buttons) {
        button2.classList.toggle("rv-on", id === view.filter);
        button2.setAttribute("aria-pressed", String(id === view.filter));
      }
      count.textContent = view.known ? view.count : "";
      const text3 = JSON.stringify(view.rows);
      if (text3 !== drawn) {
        drawn = text3;
        rows.replaceChildren(...view.rows.map((row) => rowElement(row, actions)));
      }
    };
  }

  // src/screens/local/draw.ts
  async function info(name) {
    return readInfo(jsonOf(await send("GET", `/admin/model-info?model=${encodeURIComponent(name)}`, null)));
  }
  function draw2(host) {
    const controls = element("div", "rv-local-controls");
    const list = element("div", "rv-local-list");
    list.setAttribute("aria-label", "Models on this computer");
    const details = element("div", "rv-local-details");
    const split = element("div", "rv-local-split");
    split.append(list, details);
    host.append(controls, split);
    let local;
    const showList = drawList(controls, list, {
      filter: (filter) => local?.filter(filter),
      choose: (name) => local?.choose(name)
    });
    const showDetails = drawDetails(details, (does) => local?.press(does));
    local = openLocal(
      {
        library,
        memory,
        loads,
        load: (name) => void loads.load(name),
        unload: (name) => void loads.unload(name),
        info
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
    render: draw2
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
  function loopbackOrigin(text3) {
    const afterScheme = text3.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "");
    if (afterScheme === text3 || /[/?#@\\]/.test(afterScheme)) {
      return null;
    }
    let url;
    try {
      url = new URL(text3);
    } catch {
      return null;
    }
    const good = (url.protocol === "http:" || url.protocol === "https:") && loopbackHost(url.hostname);
    return good ? url.origin : null;
  }
  function opened(search) {
    const query = new URLSearchParams(search);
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
      connect("panel", (method, path, body) => panel.call(method, path, body));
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
