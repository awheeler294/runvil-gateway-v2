(() => {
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
  function notify(kind, text) {
    if (shown.notices.some((notice) => notice.kind === kind && notice.text === text)) {
      return;
    }
    change({ ...shown, notices: [...shown.notices, { kind, text }] });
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
  function setAlert(text) {
    change({ ...shown, alert: text, unreachable: false });
  }
  function setWaiting(text) {
    change({ ...shown, waiting: text });
  }
  function watch(watcher) {
    watchers.add(watcher);
    watcher(shown);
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
  function parsed(text) {
    try {
      return JSON.parse(text);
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
      notify("error", `The Gateway sent an answer this page can't read (${answer.status}).`);
    }
    return void 0;
  }
  async function call(method, path, body = null) {
    if (!path.startsWith("/admin/")) {
      throw new Error(`the page calls only /admin/ routes, not ${path}`);
    }
    if (state !== "live") {
      return void 0;
    }
    const answer = await transport(method, path, body);
    if (state !== "live") {
      return void 0;
    }
    return read(answer);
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
  function element(tag, className, text) {
    const made = document.createElement(tag);
    made.className = className;
    if (text !== void 0) {
      made.textContent = text;
    }
    return made;
  }
  function titleBar(screenName, right) {
    const bar = element("header", "rv-titlebar");
    const mark = element("img", "rv-mark");
    mark.src = "icons/runvil-icon.png";
    mark.srcset = "icons/runvil-icon.png 1x, icons/runvil-icon@2x.png 2x";
    mark.alt = "";
    mark.width = 32;
    mark.height = 32;
    const section = element("div", "rv-section");
    section.append(screenName);
    bar.append(mark, element("span", "rv-product", PRODUCT), section, right);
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

  // src/core/poll.ts
  var UNREACHABLE_MS = 5e3;
  function showing() {
    return document.visibilityState === "visible";
  }
  function every(intervalMs, task) {
    const tick = () => {
      if (!live()) {
        return;
      }
      if (!showing()) {
        document.addEventListener("visibilitychange", tick, { once: true });
        return;
      }
      let next = false;
      const go = (delay) => {
        if (!next) {
          next = true;
          setTimeout(tick, delay);
        }
      };
      const late = setTimeout(() => go(0), intervalMs);
      void task().finally(() => {
        clearTimeout(late);
        go(isUnreachable() ? Math.min(intervalMs, UNREACHABLE_MS) : intervalMs);
      });
    };
    tick();
  }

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
    return (text) => {
      value.textContent = text;
    };
  }
  var HARDWARE_EVERY_MS = 15e3;
  function hardwarePill(host, look, read2) {
    const set = pill(host, look);
    every(HARDWARE_EVERY_MS, async () => {
      const system = await get("/admin/system");
      const text = system === void 0 ? void 0 : read2(system);
      if (text !== void 0) {
        set(text);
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
  function line(className, role, text) {
    const shown2 = element("div", `rv-notice ${className}`);
    shown2.setAttribute("role", role);
    shown2.append(element("span", "rv-notice-text", text));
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

  // src/screens/local/draw.ts
  function draw2(host) {
    const list = element("div", "rv-local-list");
    list.setAttribute("aria-label", "Models on this computer");
    const head = element("div", "rv-local-head");
    head.append(element("span", "rv-local-tab", "Local"));
    const empty = element("p", "rv-local-empty", "The model list is not built yet.");
    list.append(head, element("ul", "rv-local-rows"), empty);
    const details = element("div", "rv-local-details");
    const split = element("div", "rv-local-split");
    split.append(list, details);
    host.append(split);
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
    /**
     * Listens to Workshop at `origin`; `onRoute` is told each `rv-context`'s
     * route. Call `start` to say the page is ready.
     */
    constructor(origin, onRoute) {
      this.origin = origin;
      this.onRoute = onRoute;
      window.addEventListener("message", (event) => this.receive(event));
    }
    origin;
    onRoute;
    pending = /* @__PURE__ */ new Map();
    next = 0;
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
  function loopbackOrigin(text) {
    const afterScheme = text.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "");
    if (afterScheme === text || /[/?#@\\]/.test(afterScheme)) {
      return null;
    }
    let url;
    try {
      url = new URL(text);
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
    constructor(context, outlet) {
      this.context = context;
      this.outlet = outlet;
      window.addEventListener("hashchange", () => this.show(window.location.hash));
    }
    context;
    outlet;
    leave;
    current;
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
