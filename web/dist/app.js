(() => {
  // src/core/registry.ts
  var HASH = /^#\/[a-z0-9-]+(\/[a-z0-9-]+)*$/;
  var KEY = /^[a-z0-9-]+$/;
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
  function registerPart(part2) {
    if (part2.slot === "settings") {
      const key = part2.key;
      if (!KEY.test(key)) {
        throw new Error(`the settings section ${JSON.stringify(key)} is not a plain lower-case name`);
      }
      if (parts.some((known) => known.slot === "settings" && known.key === key)) {
        throw new Error(`the settings section ${key} is signed up twice`);
      }
    }
    parts.push(part2);
  }
  function screensFor(mode2) {
    return screens.filter((screen) => screen.modes.includes(mode2));
  }
  function menuFor(mode2) {
    return screensFor(mode2).filter((screen) => screen.menu !== void 0).sort((a, b) => (a.menu?.order ?? 0) - (b.menu?.order ?? 0));
  }
  function ordered(found) {
    return found.sort((a, b) => (a.order ?? 0) - (b.order ?? 0));
  }
  function partsFor(slot, mode2) {
    return ordered(
      parts.filter((part2) => part2.slot === slot && part2.modes.includes(mode2))
    );
  }
  function sectionsFor(mode2) {
    return ordered(parts.filter((part2) => part2.slot === "settings" && part2.modes.includes(mode2)));
  }

  // src/core/router.ts
  var HOME = "#/local";
  function backFor(screen, previous) {
    if (screen?.back === void 0) {
      return void 0;
    }
    return previous !== void 0 && (screen.backFrom ?? []).includes(previous) ? previous : screen.back;
  }
  function litEntry(entries2, address2) {
    if (address2 === void 0) {
      return void 0;
    }
    return entries2.find((entry) => address2 === entry || address2.startsWith(`${entry}/`));
  }
  function answers(screen, hash, mode2) {
    if (screen.hash === hash) {
      return true;
    }
    const prefix = `${screen.hash}/`;
    return hash.startsWith(prefix) && (screen.subpages?.(mode2) ?? []).includes(hash.slice(prefix.length));
  }
  function findScreen(hash, mode2) {
    const screens2 = screensFor(mode2);
    const screen = screens2.find((known) => answers(known, hash, mode2));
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
      const found = findScreen(hash, this.context.mode);
      if (window.location.hash !== found.hash) {
        history.replaceState(history.state, "", found.hash);
      }
      if (this.current === found.hash) {
        return;
      }
      const previous = this.current;
      this.current = found.hash;
      this.leave?.();
      this.leave = void 0;
      this.outlet.host.replaceChildren();
      this.outlet.shown(found.screen, backFor(found.screen, previous));
      const left = found.screen?.render(this.outlet.host, this.context, found.hash);
      this.leave = typeof left === "function" ? left : void 0;
    }
  };

  // src/core/frame.ts
  var PRODUCT = "Runvil Gateway";
  function element(tag, className, text8) {
    const made2 = document.createElement(tag);
    made2.className = className;
    if (text8 !== void 0) {
      made2.textContent = text8;
    }
    return made2;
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
    const toggle2 = element("button", "rv-rail-toggle", "›");
    toggle2.type = "button";
    const widen = (wide) => {
      nav.classList.toggle("rv-collapsed", !wide);
      toggle2.textContent = wide ? "‹" : "›";
      toggle2.title = wide ? "Narrow the menu" : "Widen the menu";
      toggle2.setAttribute("aria-expanded", String(wide));
    };
    widen(false);
    toggle2.addEventListener("click", () => widen(nav.classList.contains("rv-collapsed")));
    nav.append(toggle2);
    const entries2 = /* @__PURE__ */ new Map();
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
      entries2.set(screen.hash, entry);
    }
    return { nav, entries: entries2 };
  }
  function mountParts(slot, host, context) {
    for (const part2 of partsFor(slot, context.mode)) {
      const own3 = element("div", "rv-part");
      host.append(own3);
      part2.mount(own3, context);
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
    const { nav, entries: entries2 } = rail(menuFor(context.mode));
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
      shown(screen, backTo) {
        screenName.textContent = screen?.title ?? "";
        back.hidden = backTo === void 0;
        back.href = backTo ?? "";
        const lit = litEntry([...entries2.keys()], screen?.menu === void 0 ? backTo : screen.hash);
        for (const [hash, entry] of entries2) {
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
  var shown = { notices: [], unreachable: false, alert: null, waiting: null, restart: null };
  var watchers = /* @__PURE__ */ new Set();
  function change(next) {
    shown = next;
    for (const watcher of watchers) {
      watcher(shown);
    }
  }
  function notify(kind2, text8, extra = {}) {
    if (shown.notices.some((notice) => notice.kind === kind2 && notice.text === text8)) {
      return;
    }
    change({ ...shown, notices: [...shown.notices, { kind: kind2, text: text8, ...extra }] });
  }
  function clearNotices() {
    if (shown.notices.length > 0) {
      change({ ...shown, notices: [] });
    }
  }
  function clearLoadFailures(model) {
    const kept = shown.notices.filter((notice) => notice.model !== model);
    if (kept.length !== shown.notices.length) {
      change({ ...shown, notices: kept });
    }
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
  function setAlert(text8) {
    change({ ...shown, alert: text8, unreachable: false });
  }
  function setWaiting(text8) {
    change({ ...shown, waiting: text8 });
  }
  function setRestart(text8) {
    if (shown.restart !== text8) {
      change({ ...shown, restart: text8 });
    }
  }
  function clearRestart() {
    if (shown.restart !== null) {
      change({ ...shown, restart: null });
    }
  }
  function watch(watcher) {
    const own3 = (now) => watcher(now);
    watchers.add(own3);
    own3(shown);
    return () => {
      watchers.delete(own3);
    };
  }

  // src/core/typed-keys.ts
  var KEEP = "***";
  var REFERENCE = /^\$\{[A-Za-z_][A-Za-z0-9_]*\}$/;
  var KEY_ENDINGS = [
    "key",
    "keys",
    "token",
    "tokens",
    "password",
    "passwords",
    "pwd",
    "pass",
    "passphrase",
    "secret",
    "secrets",
    "credential",
    "credentials"
  ];
  var KEY_STARTS = ["key", "token", "secret", "password"];
  var KEY_PARTS = ["secret", "passw", "credential", "bearer", "apikey", "privatekey", "accesskey", "cookie", "jwt", "sessionid", "authorization"];
  function ordinary(plain) {
    return plain === "keys" || plain.endsWith("maxtokens") || plain.endsWith("completiontokens");
  }
  function normalised(name) {
    return name.toLowerCase().replace(/[^a-z0-9]/g, "");
  }
  function namesAKey(name, writeOnly2) {
    const plain = normalised(name);
    if (writeOnly2.some((marked) => normalised(marked) === plain)) {
      return true;
    }
    if (plain === "" || ordinary(plain)) {
      return false;
    }
    return KEY_ENDINGS.some((end) => plain.endsWith(end)) || KEY_STARTS.some((start2) => plain.startsWith(start2)) || KEY_PARTS.some((part2) => plain.includes(part2));
  }
  function hidesValues(name) {
    const plain = normalised(name);
    return plain.includes("header") || plain.includes("env");
  }
  function allowed(value) {
    return value === null || value === KEEP || typeof value === "string" && REFERENCE.test(value);
  }
  function part(name) {
    return name.replaceAll("~", "~0").replaceAll("/", "~1");
  }
  function find(value, at3, hidden, writeOnly2) {
    if (Array.isArray(value)) {
      for (const [index, one] of value.entries()) {
        const found = find(one, `${at3}/${index}`, hidden, writeOnly2);
        if (found !== null) {
          return found;
        }
      }
      return null;
    }
    if (value !== null && typeof value === "object") {
      for (const [name, one] of Object.entries(value)) {
        const keyPlace = hidden || namesAKey(name, writeOnly2) || hidesValues(name);
        const found = find(one, `${at3}/${part(name)}`, keyPlace, writeOnly2);
        if (found !== null) {
          return found;
        }
      }
      return null;
    }
    return hidden && !allowed(value) ? at3 : null;
  }
  function typedKeyAt(value, writeOnly2 = []) {
    return find(value, "", false, writeOnly2);
  }
  function star(value, hidden, writeOnly2) {
    if (Array.isArray(value)) {
      return value.map((one) => star(one, hidden, writeOnly2));
    }
    if (value !== null && typeof value === "object") {
      return Object.fromEntries(
        Object.entries(value).map(([name, one]) => [name, star(one, hidden || namesAKey(name, writeOnly2) || hidesValues(name), writeOnly2)])
      );
    }
    return hidden && value !== null ? KEEP : value;
  }
  function starred(value, writeOnly2 = []) {
    return star(value, false, writeOnly2);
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
  function unreadable(status2) {
    return `The Gateway sent an answer this page can't read (${status2}).`;
  }
  function connect(opened3, bridge, tell) {
    mode = opened3;
    transport = bridge ?? fetched;
    announcer = tell ?? (() => void 0);
    state = "live";
  }
  function announce(action) {
    if (state === "live" && mode === "panel") {
      announcer(action);
    }
  }
  function pageMode() {
    return mode;
  }
  function live() {
    return state === "live";
  }
  function isJson(contentType) {
    const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
    return type === "application/json" || type.endsWith("+json");
  }
  function parsed(text8) {
    try {
      return JSON.parse(text8);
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
  function readAnswer(answer) {
    if (answer.status === 0) {
      setUnreachable(true);
      return { words: UNREACHABLE, notice: false };
    }
    setUnreachable(false);
    if (answer.status === 401) {
      state = "signed-out";
      const words = mode === "panel" ? KEY_REFUSED : NOT_SIGNED_IN;
      setAlert(words);
      return { words, notice: false };
    }
    const value = isJson(answer.contentType) ? parsed(answer.body) : void 0;
    if (answer.status >= 200 && answer.status < 300 && value !== void 0) {
      return { json: value };
    }
    const message = envelopeMessage(value);
    if (message !== void 0 && answer.status >= 400) {
      return { words: message, notice: true };
    }
    return { words: answer.status === 403 ? THIS_COMPUTER_ONLY : unreadable(answer.status), notice: true };
  }
  function read(answer) {
    const done = readAnswer(answer);
    if ("json" in done) {
      return done.json;
    }
    if (done.notice) {
      notify("error", done.words);
    }
    return void 0;
  }
  function readHere(answer) {
    const done = readAnswer(answer);
    return "json" in done ? { json: done.json } : { words: done.words };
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
  async function inBrowserOnly(path) {
    if (state !== "live" || mode !== "browser") {
      return void 0;
    }
    const answer = await transport("GET", path, null);
    return state === "live" ? read(answer) : void 0;
  }
  var PLAIN_NAME = /^[A-Za-z0-9_-][A-Za-z0-9._-]*$/;
  function fileName(disposition) {
    const name = /filename="([^"]*)"/.exec(disposition ?? "")?.[1] ?? null;
    return name !== null && PLAIN_NAME.test(name) ? name : null;
  }
  async function fileInBrowser(path) {
    if (state !== "live" || mode !== "browser") {
      return void 0;
    }
    let response;
    try {
      response = await fetch(path, { method: "GET", credentials: "same-origin", cache: "no-store" });
    } catch {
      const lost = readHere({ status: 0, body: "", contentType: null });
      return "words" in lost ? { words: lost.words } : void 0;
    }
    if (state !== "live") {
      return void 0;
    }
    if (response.ok) {
      setUnreachable(false);
      return { file: await response.blob(), name: fileName(response.headers.get("content-disposition")) };
    }
    const answer = { status: response.status, body: await response.text(), contentType: response.headers.get("content-type") };
    const read2 = readHere(answer);
    return "words" in read2 ? { words: read2.words } : { words: unreadable(answer.status) };
  }
  async function stopGateway() {
    if (state !== "live" || mode !== "browser") {
      return void 0;
    }
    const answer = await transport("POST", "/shutdown", null);
    if (answer.status >= 200 && answer.status < 300) {
      state = "inert";
    }
    return answer;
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
  var NEVER_SENT = ["authorization", "x-api-key", "cookie"];
  var READING = ["GET", "HEAD"];
  var CHANGING = ["POST", "PUT", "PATCH", "DELETE"];
  var CHAT = "/v1/chat/completions";
  function asksForStream(address2, value) {
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return false;
    }
    const has = Object.hasOwn(value, "stream");
    const stream = value["stream"];
    const chat = (address2.split("?")[0] ?? "") === CHAT;
    return (chat || has) && stream !== false;
  }
  function sendable(method, address2, body, writeOnly2) {
    if (body === null) {
      return true;
    }
    if (READING.includes(method)) {
      return false;
    }
    try {
      const value = JSON.parse(body);
      return typedKeyAt(value, writeOnly2) === null && !asksForStream(address2, value);
    } catch {
      return false;
    }
  }
  function ownAddress(address2) {
    const path = address2.split("?")[0] ?? "";
    const steps = path.split("/").some((part2) => DOT_PART.test(part2));
    const stops = path === "/shutdown";
    return address2.startsWith("/") && !address2.startsWith("//") && !address2.startsWith("/\\") && !steps && !stops;
  }
  var DOT_PART = /^(\.|%2e){1,2}$/i;
  async function tryRoute(method, address2, headers, signal, body = null, writeOnly2 = []) {
    const known = READING.includes(method) || CHANGING.includes(method);
    if (state !== "live" || mode !== "browser" || signal.aborted || !ownAddress(address2) || !known || !sendable(method, address2, body, writeOnly2)) {
      return void 0;
    }
    const sent = {};
    for (const [name, value] of Object.entries(headers)) {
      if (!NEVER_SENT.includes(name.toLowerCase()) && name.toLowerCase() !== "content-type") {
        sent[name] = value;
      }
    }
    if (body !== null) {
      sent["content-type"] = "application/json";
    }
    const started = performance.now();
    let answer;
    try {
      const init = { method, credentials: "same-origin", cache: "no-store", redirect: "manual", headers: sent, signal };
      if (body !== null) {
        init.body = body;
      }
      const response = await fetch(address2, init);
      const bytes = new Uint8Array(await response.arrayBuffer());
      answer = {
        status: response.status,
        body: new TextDecoder().decode(bytes),
        contentType: response.headers.get("content-type"),
        etag: response.headers.get("etag"),
        ms: performance.now() - started,
        bytes: bytes.length
      };
      if (response.type === "opaqueredirect") {
        answer = { ...answer, redirect: true };
      }
    } catch {
      answer = { status: 0, body: "", contentType: null, etag: null, ms: performance.now() - started, bytes: 0 };
    }
    if (signal.aborted || state !== "live") {
      return void 0;
    }
    if (answer.status === 401) {
      state = "signed-out";
      setAlert(NOT_SIGNED_IN);
    }
    return answer;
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
    let stopped2 = false;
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
      if (stopped2 || !env.live()) {
        return;
      }
      if (!env.showing()) {
        unwatch = env.whenShown(tick);
        return;
      }
      round += 1;
      const mine = round;
      const go = (delay) => {
        if (mine === round && !stopped2) {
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
        stopped2 = true;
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
    const own3 = byRoute.get(route) ?? /* @__PURE__ */ new Set();
    byRoute.set(route, own3);
    own3.add(repeater);
    return () => {
      repeater.stop();
      own3.delete(repeater);
      if (own3.size === 0 && byRoute.get(route) === own3) {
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
    let text8 = JSON.stringify(initial);
    const watchers3 = /* @__PURE__ */ new Set();
    let working;
    return {
      store: {
        now: () => value,
        watch(watcher) {
          const own3 = (now) => watcher(now);
          watchers3.add(own3);
          own3(value);
          if (working === void 0) {
            working = start2();
          }
          return () => {
            if (!watchers3.delete(own3) || watchers3.size > 0) {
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
        if (nextText === text8) {
          return;
        }
        value = next;
        text8 = nextText;
        for (const watcher of [...watchers3]) {
          watcher(value);
        }
      }
    };
  }

  // src/services/fields.ts
  function at(value, key) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value[key] : void 0;
  }
  function objectOf(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value : void 0;
  }
  function text(value, fallback) {
    return typeof value === "string" ? value : fallback;
  }
  function filled(value) {
    return typeof value === "string" && value !== "" ? value : null;
  }
  function positive(value) {
    return typeof value === "number" && Number.isInteger(value) && value > 0 ? value : null;
  }
  function list(value) {
    return Array.isArray(value) ? value : [];
  }
  function loose(value) {
    return objectOf(value) ?? {};
  }

  // src/services/sheet-words.ts
  var KINDS = [
    { kind: null, label: "All" },
    { kind: "chat", label: "Chat" },
    { kind: "image", label: "Image" },
    { kind: "video", label: "Video" },
    { kind: "transcription", label: "Speech to text" },
    { kind: "speech", label: "Text to speech" },
    { kind: "embedding", label: "Embedding" },
    { kind: "classifier", label: "Classify" }
  ];
  function kindWord(kind2) {
    return KINDS.find((chip3) => chip3.kind === kind2)?.label ?? kind2;
  }
  function kindCounts(items) {
    const counts = { all: items.length };
    for (const chip3 of KINDS) {
      if (chip3.kind !== null) {
        const kind2 = chip3.kind;
        counts[kind2] = items.filter((kinds) => kinds.includes(kind2)).length;
      }
    }
    return counts;
  }
  var TIERS = {
    prime: "Prime",
    subprime: "Subprime",
    niche: "Niche",
    aggregator: "Aggregator"
  };
  function tierWord(tier) {
    return TIERS[tier] ?? tier;
  }
  function liveWord(status2) {
    return status2 === "stale" ? "stale" : "live";
  }
  var STALE_NOTE = "Catalog is stale. Models will populate once this provider is refreshed.";
  var ALL_FAMILIES = "All families";
  function contextLabel(tokens) {
    if (tokens === null) {
      return "";
    }
    if (tokens < 1e3) {
      return `${tokens} ctx`;
    }
    const thousands = Math.round(tokens / 1e3);
    return thousands < 1e3 ? `${thousands}K ctx` : `${Math.round(tokens / 1e5) / 10}M ctx`;
  }
  function two(value) {
    return String(value).padStart(2, "0");
  }
  function generatedLabel(generatedAt) {
    if (generatedAt === null) {
      return null;
    }
    const at3 = new Date(generatedAt);
    if (Number.isNaN(at3.getTime())) {
      return `Sheet generated ${generatedAt}`;
    }
    const date = `${at3.getUTCFullYear()}-${two(at3.getUTCMonth() + 1)}-${two(at3.getUTCDate())}`;
    return `Sheet generated ${date} ${two(at3.getUTCHours())}:${two(at3.getUTCMinutes())} UTC`;
  }
  function modelCount(count6) {
    if (count6 === 0) {
      return "no models";
    }
    return count6 === 1 ? "1 model" : `${count6} models`;
  }
  function snapshotsLabel(count6) {
    return count6 === 1 ? "+1 snapshot" : `+${count6} snapshots`;
  }
  function addSelectedLabel(ticked2, of) {
    return `＋ Add selected (${ticked2} of ${of})`;
  }
  function abilities(model) {
    const chips = [
      [model.images, "Vision"],
      [model.pdf, "Docs"],
      [model.audio, "Audio"],
      [model.tools, "Tools"],
      [model.thinking, "Thinking"]
    ];
    return chips.filter(([has]) => has).map(([, word2]) => word2);
  }

  // src/services/providers.ts
  var OWN_FORMATS = ["anthropic", "gemini"];
  function formatOf(provider, supported) {
    const listed = Object.hasOwn(supported, provider.name) ? supported[provider.name] : void 0;
    return typeof listed === "string" ? listed : OWN_FORMATS.includes(provider.name) ? provider.name : "openai";
  }
  function ownFormat(provider, supported) {
    return OWN_FORMATS.includes(formatOf(provider, supported));
  }
  function offerOf(provider, supported) {
    return formatOf(provider, supported) === "openai" || ownFormat(provider, supported) || provider.openaiBaseUrl !== null ? "offered" : "hidden";
  }
  function dateOf(model) {
    return model.releasedAt !== null && /^\d{4}-\d{2}-\d{2}/.test(model.releasedAt) ? model.releasedAt : null;
  }
  function newestFirst(models) {
    return models.map((model, index) => ({ model, index, date: dateOf(model) })).sort((a, b) => {
      if (a.date !== b.date) {
        if (a.date === null) {
          return 1;
        }
        if (b.date === null) {
          return -1;
        }
        return a.date < b.date ? 1 : -1;
      }
      return a.index - b.index;
    }).map((entry) => entry.model);
  }
  function kindsOf(models) {
    const found = new Set(models.map((model) => model.kind));
    const known = KINDS.map((chip3) => chip3.kind).filter((kind2) => kind2 !== null && found.has(kind2));
    const others = [...found].filter((kind2) => !known.includes(kind2));
    return [...known, ...others];
  }
  function familiesOf(models) {
    const families = new Set(models.map((model) => model.family).filter((family) => family !== null));
    return [...families].sort((a, b) => a.localeCompare(b, "en", { sensitivity: "base" }));
  }
  function visibleModels(models, kind2, family) {
    return models.filter((model) => (kind2 === null || model.kind === kind2) && (family === null || model.family === family));
  }
  function rootOf(model, byId) {
    const seen = /* @__PURE__ */ new Set([model.id]);
    let parent = model.variantOf === null ? void 0 : byId.get(model.variantOf);
    while (parent !== void 0 && !seen.has(parent.id)) {
      seen.add(parent.id);
      const next = parent.variantOf === null ? void 0 : byId.get(parent.variantOf);
      if (next === void 0) {
        return parent;
      }
      parent = next;
    }
    return void 0;
  }
  function groupSnapshots(models) {
    const byId = new Map(models.map((model) => [model.id, model]));
    const under = /* @__PURE__ */ new Map();
    const tops = [];
    for (const model of newestFirst(models)) {
      const root = rootOf(model, byId);
      if (root === void 0) {
        tops.push(model);
      } else {
        const snapshots = under.get(root.id) ?? [];
        snapshots.push({ ...model, label: model.variant ?? model.displayName });
        under.set(root.id, snapshots);
      }
    }
    return tops.map((model) => ({ model, snapshots: under.get(model.id) ?? [] }));
  }
  function isAdded(provider, model, effect) {
    return effect.some((one) => one.id === provider && one.models.some((served) => served.upstream === model));
  }
  function keySet(provider, effect) {
    return effect.some((one) => one.id === provider && one.status === "set");
  }
  function stagedEndpointIds(config) {
    if (config === null || config === void 0) {
      return null;
    }
    return list(at(config, "endpoint")).map((entry) => at(entry, "id")).filter((id) => typeof id === "string");
  }
  function isConnected(provider, effect, staged) {
    return staged === null ? effect.some((one) => one.id === provider) : staged.includes(provider);
  }
  var EMPTY_KEY = "Enter a key to connect.";
  function connectStep(provider, ticked2, connected, key, supported = {}) {
    const ids = new Set(provider.models.map((model) => model.id));
    const models = [...new Set(ticked2)].filter((id) => ids.has(id));
    if (models.length === 0) {
      return { kind: "nothing" };
    }
    if (connected) {
      return { kind: "send", id: provider.name, body: { models } };
    }
    const own3 = ownFormat(provider, supported);
    if (!own3 && provider.openaiBaseUrl === null) {
      return { kind: "refused", message: `${provider.displayName} has no OpenAI-compatible endpoint` };
    }
    if (key === null) {
      return { kind: "ask-key" };
    }
    if (key.trim() === "") {
      return { kind: "refused", message: EMPTY_KEY };
    }
    if (own3 || provider.openaiBaseUrl === null) {
      return { kind: "send", id: provider.name, body: { api_key: key, models } };
    }
    return { kind: "send", id: provider.name, body: { base_url: provider.openaiBaseUrl, api_key: key, models } };
  }
  function keyLabel(displayName) {
    return `${displayName} API key`;
  }
  function keyPlaceholder(displayName) {
    return `Paste your ${displayName} API key`;
  }
  var KEY_NOTE = "The key is kept by the Gateway, encrypted, and never shown again.";
  function removeQuestion(name, models) {
    return `Remove ${name}? Its key and its ${models} model${models === 1 ? "" : "s"} are removed when you apply the changes.`;
  }
  function canRemove(provider, effect, staged) {
    return effect.some((one) => one.id === provider) && (staged === null || staged.includes(provider));
  }

  // src/services/refusals.ts
  var STALE = "The settings changed since you opened this. Check your change and save again.";
  function isJson2(contentType) {
    const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
    return type === "application/json" || type.endsWith("+json");
  }
  function jsonBody(answer) {
    if (answer === void 0 || !isJson2(answer.contentType)) {
      return void 0;
    }
    try {
      return JSON.parse(answer.body);
    } catch {
      return void 0;
    }
  }
  function readRefusal(answer) {
    if (answer === void 0 || answer.status < 400 || answer.status === 401) {
      return void 0;
    }
    const error = at(jsonBody(answer), "error");
    const message = at(error, "message");
    if (typeof message !== "string") {
      return void 0;
    }
    const problems = list(at(error, "errors")).filter((problem) => objectOf(problem) !== void 0).map((problem) => ({ pointer: text(at(problem, "pointer"), ""), message: text(at(problem, "message"), "") }));
    return { status: answer.status, code: text(at(error, "code"), ""), message, problems };
  }

  // src/services/review.ts
  var RESTART_LINE = "Some of these take effect when the Gateway restarts.";
  var RESTART_NOTICE = "Restart the Gateway for these changes: Quit it from the tray and start it again.";
  var WHEN = {
    apply: "at once",
    next_request: "next request",
    next_load: "next load",
    next_download: "next download",
    next_start: "next start"
  };
  function whenWord(applies) {
    return WHEN[applies] ?? applies;
  }
  function valueText(value) {
    if (value === null || value === void 0) {
      return "—";
    }
    if (typeof value === "string") {
      return value === "" ? '""' : value;
    }
    return JSON.stringify(value);
  }
  function readRow(value) {
    const change2 = loose(value);
    const path = filled(change2.path);
    if (path === null) {
      return void 0;
    }
    const applies = text(change2.applies, "");
    const secret = change2.secret === true;
    const running = change2.running;
    const pending2 = change2.pending;
    return {
      path,
      now: secret ? running === null || running === void 0 ? "—" : "(unchanged)" : valueText(running),
      after: secret ? pending2 === null || pending2 === void 0 ? "(removed)" : "(new key)" : valueText(pending2),
      when: whenWord(applies),
      secret,
      restart: applies === "next_start" || change2.restart_required === true
    };
  }
  function readReview(value) {
    const reply = loose(value);
    const changes2 = reply.changes;
    if (!Array.isArray(changes2)) {
      return void 0;
    }
    return {
      pending: reply.pending === true,
      revision: filled(reply.revision),
      restartRequired: reply.restart_required === true,
      fileChanged: reply.file_changed_since_staged === true,
      config: objectOf(reply.config) ?? null,
      rows: list(changes2).map(readRow).filter((row3) => row3 !== void 0)
    };
  }

  // src/services/changes.ts
  var DIRTY = "/admin/config-dirty";
  var PENDING = "/admin/config-pending";
  var APPLY = "/admin/config-apply";
  var REVERT = "/admin/config-revert";
  var READ_AGAIN = ["/admin/config", "/admin/endpoints", "/admin/library", "/admin/profiles"];
  var DIRTY_EVERY_MS = 5e3;
  var APPLIED = "Settings applied";
  var REVERTED = "Changes reverted.";
  function readDirty(value) {
    const read2 = loose(value);
    if (read2.dirty === void 0) {
      return void 0;
    }
    return { dirty: read2.dirty === true, revision: filled(read2.revision) };
  }
  function changesStore(deps) {
    let asked2 = 0;
    let used = 0;
    let revision2 = null;
    let failed2 = null;
    const made2 = makeStore(
      { known: false, dirty: false, busy: null, restart: false, review: null },
      () => deps.every(DIRTY_EVERY_MS, () => ask(false))
    );
    const change2 = (next) => made2.set({ ...made2.store.now(), ...next });
    async function ask(fresh) {
      asked2 += 1;
      const mine = asked2;
      const value = await deps.ask(fresh);
      if (value === void 0 || mine < used) {
        return;
      }
      const read2 = readDirty(value);
      if (read2 === void 0) {
        deps.unreadable();
        return;
      }
      used = mine;
      change2({ known: true, dirty: read2.dirty });
      const now = made2.store.now();
      if (now.busy !== null) {
        return;
      }
      const newer = read2.revision !== null && read2.revision !== revision2;
      if (read2.dirty && (now.review === null || newer)) {
        if (read2.revision !== null && read2.revision === failed2) {
          return;
        }
        failed2 = await review() === void 0 ? read2.revision : null;
      } else if (!read2.dirty && now.review !== null) {
        change2({ review: null });
      }
    }
    async function review() {
      const value = deps.report(await deps.send("GET", PENDING, null));
      if (value === void 0) {
        return void 0;
      }
      const read2 = readReview(value);
      if (read2 === void 0) {
        deps.unreadable();
        return void 0;
      }
      revision2 = read2.revision;
      change2({ review: read2 });
      return read2;
    }
    async function write(path) {
      if (revision2 === null && await review() === void 0) {
        return { kind: "failed" };
      }
      if (revision2 === null) {
        return { kind: "failed" };
      }
      const answer = await deps.send("POST", `${path}?revision=${encodeURIComponent(revision2)}`, null);
      if (answer !== void 0 && answer.status === 200) {
        return answer;
      }
      const refusal = readRefusal(answer);
      if (refusal === void 0) {
        deps.report(answer);
        return { kind: "failed" };
      }
      if (refusal.status === 412) {
        return { kind: "stale", review: await review() };
      }
      return { kind: "refused", refusal };
    }
    async function done(action, answer, words) {
      revision2 = filled(loose(jsonBody(answer)).revision) ?? revision2;
      change2({ review: null });
      deps.announce(action);
      deps.notify("success", words);
      deps.settled();
      await ask(true);
    }
    async function alone(which, run) {
      if (made2.store.now().busy !== null) {
        return { kind: "busy" };
      }
      change2({ busy: which });
      try {
        return await run();
      } finally {
        change2({ busy: null });
      }
    }
    return {
      ...made2.store,
      refresh: () => ask(true),
      review,
      apply: () => alone("apply", async () => {
        const answer = await write(APPLY);
        if (!("status" in answer)) {
          return answer;
        }
        const body = loose(jsonBody(answer));
        const applied = body.applied;
        if (typeof applied !== "boolean") {
          deps.unreadable();
          return { kind: "failed" };
        }
        if (!applied) {
          revision2 = filled(body.revision) ?? revision2;
          await ask(true);
          return { kind: "nothing" };
        }
        const restartRequired = body.restart_required === true;
        if (restartRequired) {
          change2({ restart: true });
        }
        await done("apply", answer, APPLIED);
        return { kind: "applied", restartRequired };
      }),
      revert: () => alone("revert", async () => {
        const answer = await write(REVERT);
        if (!("status" in answer)) {
          return answer;
        }
        await done("revert", answer, REVERTED);
        return { kind: "reverted" };
      })
    };
  }
  var changes = changesStore({
    ask(fresh) {
      if (fresh) {
        forget(DIRTY);
      }
      return get(DIRTY);
    },
    send,
    report,
    every: (intervalMs, task) => every(intervalMs, task, DIRTY),
    notify,
    announce,
    settled() {
      for (const route of READ_AGAIN) {
        askAgain(route);
      }
    },
    unreadable: () => notify("error", unreadable(200))
  });
  function stagedOf(now) {
    if (!now.known) {
      return void 0;
    }
    if (!now.dirty) {
      return null;
    }
    return now.review === null ? void 0 : stagedEndpointIds(now.review.config) ?? [];
  }
  var stagedConnections = {
    now: () => stagedOf(changes.now()),
    watch: (watcher) => changes.watch((now) => watcher(stagedOf(now)))
  };
  async function readStagedConnections() {
    const review = await changes.review();
    return review === void 0 || !review.pending ? null : stagedEndpointIds(review.config) ?? [];
  }

  // src/services/log-links.ts
  var IN_PANEL = "To see its whole log, open Settings in a browser from the tray.";
  var LOGS_ADDRESS = "#/logs";
  var KEEP_MS = 5e3;
  var LAST_OUTPUT = "Last output:";
  var COLOUR = /\u001b\[[0-9;?]*[A-Za-z]/g;
  function safeName(name) {
    return Array.from(name, (one) => /^[A-Za-z0-9.-]$/.test(one) ? one : "_").join("");
  }
  function quotedLines(error) {
    const at3 = error.indexOf(LAST_OUTPUT);
    if (at3 < 0) {
      return [];
    }
    return error.slice(at3 + LAST_OUTPUT.length).split("\n").map((line3) => line3.replace(COLOUR, "").trim()).filter((line3) => line3 !== "");
  }
  function failedLoadTarget(name, error) {
    return error.includes(LAST_OUTPUT) ? { kind: "model", name, quoted: quotedLines(error) } : { kind: "gateway" };
  }
  function applyTarget(status2) {
    return status2 === 500 ? { kind: "gateway" } : null;
  }
  function linkWords(target) {
    return target.kind === "model" ? "Open its log" : "Open the Gateway's log";
  }
  function chooseSource(sources, target) {
    if (target.kind === "model") {
      const prefix = `llama-${safeName(target.name)}-`;
      let newest;
      for (const one of sources) {
        const rest2 = one.label.startsWith(prefix) ? one.label.slice(prefix.length) : "";
        if (one.family === "llama-server" && /^[0-9]+\.log$/.test(rest2) && (newest === void 0 || one.modified > newest.modified)) {
          newest = one;
        }
      }
      if (newest !== void 0) {
        return { id: newest.id, marked: target.quoted };
      }
    }
    const gateway = sources.find((one) => one.family === "gateway" && one.current) ?? sources.find((one) => one.family === "gateway" && one.label === "gateway.log");
    return { id: gateway?.id ?? null, marked: [] };
  }
  function failedLoadExtra(name, error, mode2) {
    if (mode2 === "panel") {
      return { aside: IN_PANEL };
    }
    const target = failedLoadTarget(name, error);
    return { link: { label: linkWords(target), open: () => openLog(target) } };
  }
  function isLoadFailure(error, model) {
    return error.startsWith(`model "${model}": `);
  }
  var pending = null;
  var watchers2 = /* @__PURE__ */ new Set();
  function goTo(address2) {
    window.location.hash = address2;
  }
  function openLog(target, go = goTo, now = Date.now) {
    pending = { target, at: now() };
    for (const watcher of watchers2) {
      watcher();
    }
    go(LOGS_ADDRESS);
  }
  function takeTarget(now = Date.now) {
    const taken = pending;
    pending = null;
    return taken !== null && now() - taken.at <= KEEP_MS ? taken.target : null;
  }
  function watchTarget(watcher) {
    const own3 = () => watcher();
    watchers2.add(own3);
    return () => {
      watchers2.delete(own3);
    };
  }

  // src/core/cleanup.ts
  function makeCleanup() {
    const kept = [];
    let done = false;
    const attempt = (stop) => {
      try {
        stop();
      } catch (error) {
        console.error("a clean-up failed", error);
      }
    };
    const cleanup = {
      add(stop) {
        if (done) {
          attempt(stop);
          return;
        }
        kept.push(stop);
      },
      watch(store, watcher) {
        cleanup.add(store.watch(watcher));
      },
      run() {
        done = true;
        for (const stop of kept.splice(0).reverse()) {
          attempt(stop);
        }
      }
    };
    return cleanup;
  }

  // src/parts/changes/controller.ts
  var STALE_REVERT = "The settings changed since you opened this. Look over the changes and choose Revert again.";
  var BAR_TITLE = "Changes not applied yet";
  var APPLYING = "Applying…";
  var REVIEW = "Review";
  var HIDE_REVIEW = "Hide review";
  var HAND_EDIT = "gateway.toml was changed by hand after these changes were staged: stage them again or revert them.";
  function countText(count6) {
    return `· ${count6} change${count6 === 1 ? "" : "s"}`;
  }
  function revertQuestion(count6) {
    const stay = "and the settings in use stay as they are.";
    if (count6 === 1) {
      return `Revert this change? It is thrown away, ${stay}`;
    }
    if (count6 === null || count6 === 0) {
      return `Revert the changes? They are thrown away, ${stay}`;
    }
    return `Revert all ${count6} changes? They are thrown away, ${stay}`;
  }
  function openBar(deps, show2) {
    const { store } = deps;
    let open = false;
    let asking = false;
    let problem = null;
    let problemLog = false;
    let problemAt = null;
    let closed = false;
    const rows3 = (now) => {
      const count6 = now.review?.rows.length ?? 0;
      return count6 === 0 ? null : count6;
    };
    const view = (now) => {
      const count6 = rows3(now);
      const fileChanged = now.review?.fileChanged === true;
      return {
        shown: now.dirty,
        count: count6 === null ? null : countText(count6),
        applying: now.busy === "apply",
        busy: now.busy !== null,
        reviewButton: open ? HIDE_REVIEW : REVIEW,
        question: asking ? revertQuestion(count6) : null,
        review: open ? {
          problem: problem ?? (fileChanged ? HAND_EDIT : null),
          problemLog: problem !== null && problemLog,
          rows: now.review?.rows ?? [],
          restartLine: now.review?.restartRequired === true ? RESTART_LINE : null
        } : null
      };
    };
    const render = () => {
      if (!closed) {
        show2(view(store.now()));
      }
    };
    const cleanup = makeCleanup();
    cleanup.watch(store, (now) => {
      if (now.restart) {
        deps.restart(RESTART_NOTICE);
      }
      if (problem !== null && (now.review?.revision ?? null) !== problemAt) {
        problem = null;
      }
      if (!now.dirty) {
        open = false;
        asking = false;
        problem = null;
      }
      render();
    });
    const outcome2 = (done, staleWords) => {
      problemLog = false;
      switch (done.kind) {
        case "refused":
          problem = done.refusal.message;
          problemLog = staleWords === null && applyTarget(done.refusal.status) !== null;
          open = true;
          break;
        case "stale":
          problem = staleWords;
          open = true;
          break;
        case "applied":
        case "reverted":
          open = false;
          break;
        default:
          break;
      }
      problemAt = store.now().review?.revision ?? null;
    };
    const idle = () => !closed && store.now().busy === null;
    return {
      async press({ does }) {
        if (closed) {
          return;
        }
        switch (does) {
          case "review":
            open = !open;
            render();
            if (open && store.now().review === null) {
              await store.review();
            }
            break;
          case "apply":
            if (!idle()) {
              return;
            }
            asking = false;
            problem = null;
            deps.clearNotices();
            render();
            outcome2(await store.apply(), null);
            break;
          case "revert":
            if (!idle()) {
              return;
            }
            asking = true;
            break;
          case "no":
            asking = false;
            break;
          case "yes":
            if (!idle()) {
              return;
            }
            asking = false;
            problem = null;
            render();
            outcome2(await store.revert(), STALE_REVERT);
            break;
        }
        render();
      },
      stop() {
        closed = true;
        cleanup.run();
      }
    };
  }

  // src/parts/changes/draw.ts
  function button(className, words, focus, act, disabled = false) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.disabled = disabled;
    made2.dataset["focus"] = focus;
    made2.addEventListener("click", act);
    return made2;
  }
  function line(className, role, cells) {
    const made2 = element("div", className);
    made2.setAttribute("role", "row");
    for (const [cellClass, words] of cells) {
      const cell2 = element("span", cellClass, words);
      cell2.setAttribute("role", role);
      made2.append(cell2);
    }
    return made2;
  }
  function reviewBox(review, busy, act, links) {
    const box = element("div", "rv-review");
    if (review.problem !== null) {
      const problem = element("div", "rv-review-problem");
      problem.setAttribute("role", "alert");
      problem.append(element("span", "rv-review-problem-text", review.problem));
      if (links && review.problemLog) {
        const target = { kind: "gateway" };
        problem.append(button("rv-review-log", `${linkWords(target)} →`, "problem-log", () => openLog(target)));
      }
      problem.append(button("rv-review-revert rv-cbar-danger", "Revert", "problem-revert", () => act({ does: "revert" }), busy));
      box.append(problem);
    }
    const table2 = element("div", "rv-review-table");
    table2.setAttribute("role", "table");
    table2.setAttribute("aria-label", "Changes not applied");
    table2.append(
      line("rv-review-head", "columnheader", [
        ["rv-review-h", "Setting"],
        ["rv-review-h", "Now"],
        ["rv-review-h", "After"],
        ["rv-review-h", "Takes effect"]
      ])
    );
    for (const row3 of review.rows) {
      const shown3 = line("rv-review-row", "cell", [
        ["rv-review-path", row3.path],
        [`rv-review-now${row3.secret ? " rv-review-key" : ""}`, row3.now],
        [`rv-review-after${row3.secret ? " rv-review-key" : ""}`, row3.after],
        [`rv-review-when${row3.restart ? " rv-review-restart" : ""}`, row3.when]
      ]);
      table2.append(shown3);
    }
    box.append(table2);
    if (review.restartLine !== null) {
      box.append(element("div", "rv-review-foot", review.restartLine));
    }
    return box;
  }
  function barParts(view, act, links) {
    if (!view.shown) {
      return [];
    }
    const bar = element("div", "rv-cbar");
    bar.setAttribute("role", "region");
    bar.setAttribute("aria-label", BAR_TITLE);
    const dot = element("span", "rv-cbar-dot");
    dot.setAttribute("aria-hidden", "true");
    const words = element("div", "rv-cbar-text");
    words.append(element("b", "rv-cbar-title", BAR_TITLE));
    if (view.count !== null) {
      words.append(" ", element("span", "rv-cbar-count", view.count));
    }
    const actions = element("div", "rv-cbar-actions");
    if (view.applying) {
      const spin = element("span", "rv-cbar-spin");
      spin.setAttribute("aria-hidden", "true");
      const applying = element("span", "rv-cbar-applying", APPLYING);
      applying.setAttribute("role", "status");
      actions.append(spin, applying);
    }
    actions.append(
      button("rv-cbar-review rv-cbar-btn2", view.reviewButton, "review", () => act({ does: "review" }), view.busy),
      button("rv-cbar-apply rv-cbar-btn", "Apply", "apply", () => act({ does: "apply" }), view.busy),
      button("rv-cbar-revert rv-cbar-btn2", "Revert", "revert", () => act({ does: "revert" }), view.busy)
    );
    bar.append(dot, words, actions);
    const drawn = [bar];
    if (view.question !== null) {
      const ask = element("div", "rv-cbar-confirm");
      const buttons = element("div", "rv-cbar-confirm-actions");
      buttons.append(
        button("rv-cbar-yes rv-cbar-danger", "Revert", "yes", () => act({ does: "yes" })),
        button("rv-cbar-no rv-cbar-btn2", "Cancel", "no", () => act({ does: "no" }))
      );
      ask.append(element("span", "rv-cbar-question", view.question), buttons);
      drawn.push(ask);
    }
    if (view.review !== null) {
      drawn.push(reviewBox(view.review, view.busy, act, links));
    }
    return drawn;
  }
  function focused(place2) {
    const now = document.activeElement;
    return now instanceof HTMLElement && place2.contains(now) ? now.dataset["focus"] : void 0;
  }
  function draw(host, context) {
    const place2 = element("div", "rv-cbar-wrap");
    place2.hidden = true;
    host.append(place2);
    let wanted;
    const show2 = (view) => {
      const now = document.activeElement;
      if (now !== null && now !== document.body && !place2.contains(now)) {
        wanted = void 0;
      } else {
        wanted = focused(place2) ?? wanted;
      }
      place2.replaceChildren(...barParts(view, (press) => void bar.press(press), context.mode === "browser"));
      place2.hidden = !view.shown;
      const again = wanted === void 0 ? null : place2.querySelector(`[data-focus="${CSS.escape(wanted)}"]`);
      if (again !== null && !again.disabled) {
        again.focus();
      }
    };
    const bar = openBar({ store: changes, restart: setRestart, clearNotices }, show2);
    return () => bar.stop();
  }

  // src/parts/changes/register.ts
  registerPart({
    slot: "screen.top",
    modes: ["browser", "panel"],
    order: 10,
    mount: draw
  });

  // src/core/hardware.ts
  var SYSTEM = "/admin/system";
  var HARDWARE_EVERY_MS = 15e3;
  function systemSource(deps) {
    const made2 = makeStore(
      void 0,
      () => deps.every(HARDWARE_EVERY_MS, async () => {
        const answer = await deps.ask();
        if (answer !== void 0) {
          made2.set(answer);
        }
      })
    );
    return made2.store;
  }
  var systemAnswers = systemSource({
    ask: () => get(SYSTEM),
    every: (intervalMs, task) => every(intervalMs, task, SYSTEM)
  });

  // src/core/pill.ts
  var NOT_YET = "…";
  function pill(host, look) {
    const shown3 = element("div", "rv-pill");
    shown3.title = look.label;
    const icon = element("span", "rv-pill-icon", look.icon);
    icon.setAttribute("aria-hidden", "true");
    const value = element("b", "rv-pill-value", NOT_YET);
    shown3.append(icon, value, element("span", "rv-pill-unit", look.unit));
    host.append(shown3);
    return (text8) => {
      value.textContent = text8;
    };
  }
  function hardwarePill(host, look, read2) {
    const set = pill(host, look);
    systemAnswers.watch((system) => {
      const text8 = system === void 0 ? void 0 : read2(system);
      if (text8 !== void 0) {
        set(text8);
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
  function readRow2(value) {
    const m = loose(value);
    const name = m.name;
    if (typeof name !== "string" || name === "") {
      return void 0;
    }
    const title = text(m.title, "");
    const size3 = m.size_bytes;
    const files = m.files;
    const first = Array.isArray(files) ? files[0] : void 0;
    return {
      name,
      title: title === "" ? name : title,
      author: text(m.author, ""),
      quant: text(m.quant, ""),
      repo: text(m.repo, null),
      downloaded: m.downloaded === true,
      sizeBytes: typeof size3 === "number" && Number.isFinite(size3) && size3 > 0 ? size3 : 0,
      state: text(m.state, "unloaded"),
      error: text(m.error, null),
      loaded: m.loaded === true,
      removable: m.removable === true,
      file: typeof first === "string" && first !== "" ? first : null
    };
  }
  function readLibrary(value) {
    const models = loose(value).models;
    if (!Array.isArray(models)) {
      return void 0;
    }
    return models.map(readRow2).filter((row3) => row3 !== void 0);
  }
  function libraryStore(deps) {
    let asked2 = 0;
    let used = 0;
    const made2 = makeStore({ known: false, rows: [] }, () => deps.every(LIST_EVERY_MS, () => ask(false)));
    async function ask(fresh) {
      asked2 += 1;
      const mine = asked2;
      const value = await deps.ask(fresh);
      if (value === void 0 || mine < used) {
        return;
      }
      const rows3 = readLibrary(value);
      if (rows3 === void 0) {
        deps.unreadable();
        return;
      }
      used = mine;
      made2.set({ known: true, rows: rows3 });
    }
    return { ...made2.store, refresh: () => ask(true) };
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
  function readRow3(value) {
    const m = loose(value);
    const source = m.source;
    if (typeof source !== "string" || source === "") {
      return void 0;
    }
    const id = m.id;
    const fraction = m.fraction;
    return {
      id: typeof id === "number" && Number.isInteger(id) && id >= 0 ? id : null,
      source,
      status: text(m.status, ""),
      error: text(m.error, null),
      fraction: typeof fraction === "number" && Number.isFinite(fraction) ? Math.min(1, Math.max(0, fraction)) : null,
      model: text(m.model, null),
      startedBy: text(m.started_by, "download")
    };
  }
  function readDownloads(value) {
    const rows3 = loose(value).downloads;
    return Array.isArray(rows3) ? rows3.map(readRow3).filter((row3) => row3 !== void 0) : void 0;
  }
  function dueToAsk(rows3, sinceMs) {
    return sinceMs >= (rows3.some((row3) => row3.status === "running") ? RUNNING_EVERY_MS : IDLE_EVERY_MS);
  }
  function percentOf(fraction) {
    return fraction === null ? 0 : Math.floor(Math.min(1, Math.max(0, fraction)) * 100);
  }
  var NAME_MAX = 26;
  function rollup(rows3) {
    const running = rows3.filter((row3) => row3.status === "running");
    const first = running[0];
    if (first === void 0) {
      return null;
    }
    const average = running.reduce((sum, row3) => sum + (row3.fraction ?? 0), 0) / running.length;
    if (running.length > 1) {
      return { label: `${running.length} downloads`, whole: null, percent: percentOf(average) };
    }
    const characters2 = Array.from(first.source);
    return characters2.length > NAME_MAX ? { label: `${characters2.slice(0, NAME_MAX).join("")}…`, whole: first.source, percent: percentOf(average) } : { label: first.source, whole: null, percent: percentOf(average) };
  }
  function runningFor(rows3, source) {
    const wanted = source.toLowerCase();
    return rows3.find((row3) => row3.status === "running" && row3.source.toLowerCase() === wanted);
  }
  function endings(seen, rows3) {
    const listed = new Set(rows3.map((row3) => row3.id));
    const next = new Set([...seen].filter((id) => listed.has(id)));
    const notices = [];
    for (const row3 of rows3) {
      if (row3.id === null) {
        continue;
      }
      if (row3.status === "running") {
        next.add(row3.id);
      } else if (next.delete(row3.id)) {
        if (row3.status === "done") {
          notices.push({ kind: "success", text: `Download finished: ${row3.source}` });
        } else if (row3.status === "cancelled") {
          notices.push({ kind: "error", text: "Download cancelled" });
        } else {
          notices.push({ kind: "error", text: `Download failed: ${row3.error ?? row3.source}` });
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
    const made2 = makeStore(
      { known: false, rows: [], starting: [], cancelling: [] },
      () => deps.every(RUNNING_EVERY_MS, async () => {
        if (dueToAsk(made2.store.now().rows, deps.now() - lastAsked)) {
          await ask();
        }
      })
    );
    const change2 = (next) => made2.set({ ...made2.store.now(), ...next });
    async function ask() {
      lastAsked = deps.now();
      asked2 += 1;
      const mine = asked2;
      const value = deps.report(await deps.send("GET", DOWNLOADS, null));
      if (value === void 0 || mine < used) {
        return;
      }
      const rows3 = readDownloads(value);
      if (rows3 === void 0) {
        return;
      }
      used = mine;
      const ended = endings(seen, rows3);
      seen = ended.seen;
      for (const notice of ended.notices) {
        deps.notify(notice.kind, notice.text);
      }
      change2({ known: true, rows: rows3 });
      const runs = rows3.some((row3) => row3.status === "running");
      if (runs && following === void 0) {
        following = made2.store.watch(() => void 0);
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
      ...made2.store,
      async start(source) {
        const key = source.toLowerCase();
        const now = made2.store.now();
        if (now.starting.includes(key) || runningFor(now.rows, source) !== void 0) {
          return;
        }
        change2({ starting: [...now.starting, key] });
        try {
          const answer = await deps.send("POST", DOWNLOADS, JSON.stringify({ source }));
          const job = deps.report(answer);
          const id = loose(job).id;
          if (answer !== void 0 && (answer.status === 200 || answer.status === 202)) {
            if (typeof id === "number" && Number.isInteger(id)) {
              seen.add(id);
            }
            deps.announce("download-started");
          }
          await ask();
        } finally {
          change2({ starting: made2.store.now().starting.filter((one) => one !== key) });
        }
      },
      async cancel(id) {
        if (made2.store.now().cancelling.includes(id)) {
          return;
        }
        change2({ cancelling: [...made2.store.now().cancelling, id] });
        try {
          deps.report(await deps.send("DELETE", `${DOWNLOADS}/${id}`, null));
          await ask();
        } finally {
          change2({ cancelling: made2.store.now().cancelling.filter((one) => one !== id) });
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
      const shown3 = rollup(now.rows);
      bar.hidden = shown3 === null;
      if (shown3 === null) {
        return;
      }
      if (name.textContent !== shown3.label) {
        name.textContent = shown3.label;
      }
      if (shown3.whole === null) {
        name.removeAttribute("title");
      } else {
        name.title = shown3.whole;
      }
      track.value = shown3.percent;
      percent.textContent = `${shown3.percent}%`;
    });
  }

  // src/parts/downloads/register.ts
  registerPart({
    slot: "titlebar.right",
    modes: ["browser"],
    order: 5,
    mount: drawBar
  });

  // src/services/gateway-stopped.ts
  var made = makeStore(false, () => () => void 0);
  var stopped = made.store;
  function markStopped() {
    made.set(true);
  }

  // src/services/stage-settings.ts
  var CONFIG = "/admin/config";
  var PENDING2 = "/admin/config-pending";
  var NotJson = class extends Error {
  };
  var SPACE = /* @__PURE__ */ new Set([" ", "	", "\n", "\r"]);
  var LITERAL = /^(?:-?(?:0|[1-9]\d*)(?:\.\d+)?(?:[eE][+-]?\d+)?|true|false|null)$/;
  function skip(text8, from) {
    let i = from;
    while (i < text8.length && SPACE.has(text8.charAt(i))) {
      i += 1;
    }
    return i;
  }
  function stringEnd(text8, from) {
    let i = from + 1;
    while (i < text8.length) {
      const c = text8.charAt(i);
      if (c === "\\") {
        i += 2;
      } else if (c === '"') {
        return i + 1;
      } else {
        i += 1;
      }
    }
    throw new NotJson();
  }
  function members(text8, from) {
    const list2 = [];
    let i = skip(text8, from + 1);
    if (text8.charAt(i) === "}") {
      return { list: list2, close: i };
    }
    for (; ; ) {
      if (text8.charAt(i) !== '"') {
        throw new NotJson();
      }
      const keyEnd = stringEnd(text8, i);
      const key = JSON.parse(text8.slice(i, keyEnd));
      i = skip(text8, keyEnd);
      if (text8.charAt(i) !== ":") {
        throw new NotJson();
      }
      const start2 = skip(text8, i + 1);
      const end = valueEnd(text8, start2);
      list2.push({ key, start: start2, end });
      i = skip(text8, end);
      if (text8.charAt(i) === "}") {
        return { list: list2, close: i };
      }
      if (text8.charAt(i) !== ",") {
        throw new NotJson();
      }
      i = skip(text8, i + 1);
    }
  }
  function valueEnd(text8, from) {
    const c = text8.charAt(from);
    if (c === '"') {
      return stringEnd(text8, from);
    }
    if (c === "{") {
      return members(text8, from).close + 1;
    }
    if (c === "[") {
      let i2 = skip(text8, from + 1);
      if (text8.charAt(i2) === "]") {
        return i2 + 1;
      }
      for (; ; ) {
        i2 = skip(text8, valueEnd(text8, i2));
        if (text8.charAt(i2) === "]") {
          return i2 + 1;
        }
        if (text8.charAt(i2) !== ",") {
          throw new NotJson();
        }
        i2 = skip(text8, i2 + 1);
      }
    }
    let i = from;
    while (i < text8.length && !SPACE.has(text8.charAt(i)) && !",]}".includes(text8.charAt(i))) {
      i += 1;
    }
    if (!LITERAL.test(text8.slice(from, i))) {
      throw new NotJson();
    }
    return i;
  }
  function find2(list2, key) {
    return list2.filter((member) => member.key === key).at(-1);
  }
  function setIn(text8, from, path, value) {
    const [key, ...rest2] = path;
    const { list: list2, close } = members(text8, from);
    const found = find2(list2, key);
    if (found !== void 0) {
      if (rest2.length === 0) {
        return text8.slice(0, found.start) + value + text8.slice(found.end);
      }
      if (text8.charAt(found.start) !== "{") {
        throw new NotJson();
      }
      return setIn(text8, found.start, rest2, value);
    }
    const inner = rest2.reduceRight((made2, name) => `{${JSON.stringify(name)}:${made2}}`, value);
    const member = `${JSON.stringify(key)}:${inner}`;
    const last = list2.at(-1);
    return last === void 0 ? text8.slice(0, close) + member + text8.slice(close) : `${text8.slice(0, last.end)},${member}${text8.slice(last.end)}`;
  }
  function setAt(text8, path, value) {
    try {
      const start2 = skip(text8, 0);
      if (text8.charAt(start2) !== "{" || skip(text8, valueEnd(text8, start2)) !== text8.length) {
        return void 0;
      }
      return setIn(text8, start2, path, value);
    } catch {
      return void 0;
    }
  }
  function configText(body) {
    try {
      const start2 = skip(body, 0);
      if (body.charAt(start2) !== "{") {
        return void 0;
      }
      const found = find2(members(body, start2).list, "config");
      return found === void 0 || body.charAt(found.start) !== "{" ? void 0 : body.slice(found.start, found.end);
    } catch {
      return void 0;
    }
  }
  function valueAt(value, path) {
    return path.reduce((place2, key) => at(place2, key), value);
  }
  async function readBase(deps) {
    const pendingAnswer = await deps.send("GET", PENDING2, null);
    const pending2 = deps.report(pendingAnswer);
    if (pending2 === void 0 || pendingAnswer === void 0) {
      return void 0;
    }
    const staged = loose(pending2);
    const revision2 = filled(staged.revision);
    if (revision2 === null) {
      deps.unreadable();
      return void 0;
    }
    let answer = pendingAnswer;
    let value = pending2;
    if (staged.pending !== true) {
      const read2 = await deps.send("GET", CONFIG, null);
      const config = deps.report(read2);
      if (config === void 0 || read2 === void 0) {
        return void 0;
      }
      answer = read2;
      value = config;
    }
    const text8 = configText(answer.body);
    if (text8 === void 0) {
      deps.unreadable();
      return void 0;
    }
    return { text: text8, config: loose(value).config, revision: revision2 };
  }
  function settingsStager(deps) {
    return {
      async stage(path, change2) {
        const base = await readBase(deps);
        if (base === void 0) {
          return { kind: "failed" };
        }
        const current = valueAt(base.config, path);
        const next = change2(current === void 0 ? void 0 : JSON.parse(JSON.stringify(current)));
        if (next === void 0) {
          return { kind: "unchanged" };
        }
        const config = setAt(base.text, path, JSON.stringify(next));
        if (config === void 0) {
          deps.unreadable();
          return { kind: "failed" };
        }
        const put = `${CONFIG}?revision=${encodeURIComponent(base.revision)}`;
        const answer = await deps.send("PUT", put, `{"config":${config}}`);
        if (answer !== void 0 && answer.status === 200) {
          await deps.staged();
          return { kind: "staged" };
        }
        const refusal = readRefusal(answer);
        if (refusal === void 0) {
          deps.report(answer);
          return { kind: "failed" };
        }
        if (refusal.status === 412) {
          deps.stale();
          return { kind: "stale", message: STALE };
        }
        return { kind: "refused", refusal };
      }
    };
  }
  var settings = settingsStager({
    send,
    report,
    async staged() {
      askAgain(CONFIG);
      await changes.refresh();
    },
    stale() {
      void changes.refresh();
      void changes.review();
      askAgain(CONFIG);
    },
    unreadable: () => notify("error", unreadable(200))
  });

  // src/parts/gateway/controller.ts
  function openStop(deps, show2) {
    const shown3 = deps.mode() === "browser";
    let view = { phase: "idle", error: null, shown: shown3 };
    const set = (next) => {
      view = { ...view, ...next };
      show2(view);
    };
    show2(view);
    return {
      async press(does) {
        if (!shown3 || view.phase === "stopped") {
          return;
        }
        if (does === "ask") {
          set({ phase: "asking", error: null });
        } else if (does === "cancel") {
          set({ phase: "idle" });
        } else if (view.phase === "asking") {
          const reply = await deps.stop();
          set(reply.kind === "accepted" ? { phase: "stopped", error: null } : { phase: "idle", error: reply.words });
        }
      }
    };
  }

  // src/parts/gateway/words.ts
  var LIST_HEADING = "Settings";
  var NO_SETTINGS = "The settings could not be read.";
  var STOP_HEADING = "Stop";
  var STOP_NOTE = "Stops the Gateway. Workshop and other programs cannot reach it until it is started again.";
  var STOP_BUTTON = "Stop the Gateway";
  var QUESTION = "Stop the Gateway? Programs using it lose their models until it is started again.";
  var YES = "Stop";
  var NO = "Cancel";
  var STOPPED = "The Gateway has stopped. Start it again, then open Settings from its tray icon.";
  var NAMES = {
    "local.max_loaded_models": "Models loaded at once",
    "local.idle_unload_seconds": "Unload a model after this many idle seconds",
    "timeouts.first_token_seconds": "Longest wait for a reply to start (seconds)",
    "downloads.speed_limit_mbps": "Download speed limit (Mbit/s)",
    "server.bind": "Listen address",
    "hf.base_url": "Hugging Face address"
  };
  function nameOf(key) {
    const name = NAMES[key];
    return name === void 0 ? { name: key, keyLine: null } : { name, keyLine: key };
  }

  // src/parts/gateway/read.ts
  var SECTIONS = ["server", "timeouts", "local", "downloads", "hf", "ui"];
  var REPORT_KEYS = ["state", "address", "error", "exists", "folders", "free_bytes", "home_dir", "hub_dir", "set_by", "status", "hint", "writable"];
  var SOURCES = {
    default: "the default",
    file: "gateway.toml",
    environment: "an environment variable",
    command_line: "the command line",
    stored: "the saved settings"
  };
  function show(value) {
    return typeof value === "string" ? value : JSON.stringify(value);
  }
  function scalar(value) {
    return typeof value === "string" || typeof value === "number" || typeof value === "boolean";
  }
  function row(key, one) {
    if (!scalar(one.value) || REPORT_KEYS.some((name) => name in one)) {
      return void 0;
    }
    const source = text(one.source, "default");
    const editable = one.changeable === true;
    const fixed = source === "environment" ? "Set by an environment variable." : "Change this by editing gateway.toml.";
    const note = `Default ${show(one.default)}. ${editable ? `From ${SOURCES[source] ?? source}.` : fixed}`;
    return { key, ...nameOf(key), value: show(one.value), kind: one.value, editable, applies: text(one.applies, "").replaceAll("_", " "), note };
  }
  function readGateway(config) {
    const settings2 = objectOf(loose(config).settings);
    if (settings2 === void 0) {
      return [];
    }
    const rows3 = [];
    for (const section of SECTIONS) {
      for (const key of Object.keys(settings2).filter((name) => name.startsWith(`${section}.`))) {
        const made2 = objectOf(at(settings2, key)) === void 0 ? void 0 : row(key, loose(at(settings2, key)));
        if (made2 !== void 0) {
          rows3.push(made2);
        }
      }
    }
    return rows3;
  }
  function valueFor(typed, kind2) {
    const trimmed = typed.trim();
    if (typeof kind2 === "number" && trimmed !== "" && Number.isFinite(Number(trimmed))) {
      return Number(trimmed);
    }
    if (typeof kind2 === "boolean" && (trimmed === "true" || trimmed === "false")) {
      return trimmed === "true";
    }
    return typed;
  }

  // src/parts/gateway/draw.ts
  async function stopReply() {
    const answer = await stopGateway();
    if (answer !== void 0 && answer.status >= 200 && answer.status < 300) {
      return { kind: "accepted" };
    }
    const read2 = answer === void 0 ? void 0 : readHere(answer);
    return { kind: "refused", words: read2 !== void 0 && "words" in read2 ? read2.words : "The Gateway did not stop." };
  }
  function button2(className, text8, onClick) {
    const made2 = element("button", className, text8);
    made2.type = "button";
    made2.addEventListener("click", onClick);
    return made2;
  }
  function draw2(host) {
    const place2 = element("div", "rv-gateway");
    host.append(place2);
    const list2 = element("div", "rv-gw-list");
    const notice = element("div", "rv-gw-err");
    notice.hidden = true;
    notice.setAttribute("role", "alert");
    const box = element("div", "rv-gw-stop");
    place2.append(element("p", "rv-gw-grp", LIST_HEADING), notice, list2, box);
    let closed = false;
    const stage = async (row3, typed) => {
      const path = row3.key.split(".");
      const value = valueFor(typed, row3.kind);
      const outcome2 = await settings.stage(path, () => value);
      if (closed) {
        return;
      }
      const message = outcome2.kind === "refused" ? outcome2.refusal.problems[0]?.message ?? outcome2.refusal.message : outcome2.kind === "stale" ? outcome2.message : outcome2.kind === "failed" ? "The change was not staged." : null;
      notice.hidden = message === null;
      notice.textContent = message;
    };
    const drawRows = (rows3) => {
      list2.replaceChildren(
        ...rows3.length === 0 ? [element("p", "rv-gw-none", NO_SETTINGS)] : [],
        ...rows3.map((row3) => {
          const line3 = element("div", row3.editable ? "rv-gw-row" : "rv-gw-row rv-gw-ro");
          const name = element("div", "rv-gw-k", row3.name);
          if (row3.keyLine !== null) {
            name.append(element("small", "rv-gw-key", row3.keyLine));
          }
          const value = element("div", "rv-gw-v");
          if (row3.editable) {
            const input = element("input", "rv-gw-input");
            input.type = "text";
            input.value = row3.value;
            input.autocomplete = "off";
            input.spellcheck = false;
            input.setAttribute("aria-label", row3.key);
            input.addEventListener("change", () => void stage(row3, input.value));
            value.append(input);
          } else {
            value.textContent = row3.value;
          }
          const note = element("div", "rv-gw-m");
          note.append(`Takes effect: ${row3.applies}.`, element("br", ""), row3.note);
          line3.append(name, value, note);
          return line3;
        })
      );
    };
    const drawStop = (view) => {
      if (view.phase === "stopped") {
        markStopped();
        const words = element("p", "rv-gw-stopped", STOPPED);
        words.setAttribute("role", "status");
        place2.replaceChildren(words);
        return;
      }
      box.hidden = !view.shown;
      if (!view.shown) {
        box.replaceChildren();
        return;
      }
      const parts2 = [element("p", "rv-gw-grp", STOP_HEADING), element("p", "rv-gw-note", STOP_NOTE)];
      if (view.phase === "asking") {
        const ask = element("div", "rv-gw-ask");
        ask.append(
          element("span", "rv-gw-q", QUESTION),
          button2("rv-gw-yes", YES, () => void stop.press("stop")),
          button2("rv-gw-no", NO, () => void stop.press("cancel"))
        );
        parts2.push(ask);
      } else {
        parts2.push(button2("rv-gw-danger", STOP_BUTTON, () => void stop.press("ask")));
        if (view.error !== null) {
          const red = element("div", "rv-gw-err", view.error);
          red.setAttribute("role", "alert");
          parts2.push(red);
        }
      }
      box.replaceChildren(...parts2);
    };
    const stop = openStop({ mode: pageMode, stop: stopReply }, drawStop);
    forget("/admin/config");
    void get("/admin/config").then((config) => {
      if (!closed) {
        drawRows(readGateway(config));
      }
    });
    return () => {
      closed = true;
    };
  }

  // src/parts/gateway/register.ts
  registerPart({
    slot: "settings",
    key: "gateway",
    label: "Gateway",
    order: 20,
    modes: ["browser", "panel"],
    mount: draw2
  });

  // src/parts/llama-cpp/cards.ts
  function button3(className, words, act, busy = false) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.disabled = busy;
    made2.addEventListener("click", act);
    return made2;
  }
  function card(className, title) {
    const made2 = element("section", `rv-llama-card ${className}`);
    made2.append(element("h3", "rv-llama-title", title));
    return made2;
  }
  function row2(...children) {
    const made2 = element("div", "rv-llama-row");
    made2.append(...children);
    return made2;
  }
  function question(view, where, act) {
    const asked2 = view.question;
    if (asked2 === null || asked2.where !== where) {
      return [];
    }
    const box = element("div", "rv-llama-question");
    box.setAttribute("role", "alertdialog");
    const actions = element("div", "rv-llama-question-actions");
    actions.append(
      button3(asked2.danger ? "rv-llama-yes rv-llama-danger" : "rv-llama-yes rv-llama-btn", asked2.yes, () => act({ does: "yes" })),
      button3("rv-llama-no rv-llama-btn2", "Cancel", () => act({ does: "no" }))
    );
    box.append(element("span", "rv-llama-question-text", asked2.text), actions);
    return [box];
  }
  function jobCard(view) {
    if (view.job !== null) {
      const shown3 = card("rv-llama-job", view.job.title);
      const bar = element("div", "rv-llama-bar");
      bar.setAttribute("role", "progressbar");
      bar.setAttribute("aria-valuenow", String(view.job.percent));
      const fill = element("i", "");
      fill.style.width = `${view.job.percent}%`;
      bar.append(fill);
      shown3.append(bar, row2(element("span", "rv-llama-message", view.job.message)));
      return [shown3];
    }
    if (view.outcome !== null) {
      const shown3 = element("div", `rv-llama-outcome ${view.outcome.kind === "ok" ? "rv-llama-done" : "rv-llama-failed"}`);
      shown3.setAttribute("role", "status");
      shown3.append(...view.outcome.lines.map((line3) => element("div", "rv-llama-outcome-line", line3)));
      return [shown3];
    }
    return [];
  }
  function notesList(view) {
    if (view.notes === null) {
      return [];
    }
    const list2 = element("ul", "rv-llama-notes");
    for (const change2 of view.notes.items) {
      const item2 = element("li", "rv-llama-change");
      if (change2.tag !== null) {
        item2.append(element("b", "rv-llama-change-tag", change2.tag));
      }
      item2.append(element("span", "rv-llama-summary", change2.summary));
      if (change2.url !== null) {
        const anchor = element("a", "rv-llama-link", "release page");
        anchor.href = change2.url;
        anchor.target = "_blank";
        anchor.rel = "noopener noreferrer";
        item2.append(" ", anchor);
      }
      list2.append(item2);
    }
    for (const line3 of [view.notes.more, view.notes.problem]) {
      if (line3 !== null) {
        list2.append(element("li", "rv-llama-more", line3));
      }
    }
    return [list2];
  }
  function mainCard(view, act) {
    if (view.installed !== null) {
      const now = view.installed;
      const shown3 = card("rv-llama-installed", "Installed");
      const facts = row2(element("b", "rv-llama-tag", now.tag));
      if (now.build !== "") {
        facts.append(element("span", "rv-llama-pill rv-llama-build", now.build));
      }
      if (now.age !== null) {
        facts.append(element("span", "rv-llama-age", now.age));
      }
      if (now.update !== null) {
        facts.append(element("span", "rv-llama-pill rv-llama-acc rv-llama-available", now.update));
      } else if (now.upToDate) {
        facts.append(element("span", "rv-llama-pill rv-llama-good rv-llama-current", "Up to date"));
      }
      shown3.append(facts);
      if (now.problem !== null) {
        shown3.append(row2(element("span", "rv-llama-problem", now.problem)));
      }
      if (now.updateButton !== null) {
        const actions = row2(button3("rv-llama-update rv-llama-btn", now.updateButton, () => act({ does: "update" }), view.busy));
        if (now.notesButton !== null) {
          actions.append(button3("rv-llama-whatsnew rv-llama-btn2", now.notesButton, () => act({ does: "notes" })));
        }
        actions.classList.add("rv-llama-actions");
        shown3.append(actions);
      }
      shown3.append(...question(view, "update", act), ...notesList(view));
      return [shown3];
    }
    if (view.install !== null) {
      const now = view.install;
      const shown3 = card("rv-llama-install", "Install llama.cpp");
      const pick2 = element("select", "rv-llama-pick");
      pick2.setAttribute("aria-label", "Build to install");
      for (const choice of now.choices) {
        const option = element("option", "", choice.label);
        option.value = choice.value;
        option.selected = choice.value === now.pick;
        pick2.append(option);
      }
      pick2.addEventListener("change", () => act({ does: "pick", backend: pick2.value }));
      const actions = row2(pick2, button3("rv-llama-install-button rv-llama-btn", "Install llama.cpp", () => act({ does: "install" }), view.busy));
      actions.classList.add("rv-llama-actions");
      shown3.append(row2(element("span", "rv-llama-where", now.text)), actions, ...question(view, "install", act));
      return [shown3];
    }
    if (view.unmanaged !== null) {
      const shown3 = card("rv-llama-unmanaged", "Installed");
      shown3.append(row2(element("span", "rv-llama-reason", view.unmanaged)));
      return [shown3];
    }
    return [];
  }
  function buildsCard(view, act) {
    const now = view.builds;
    if (now === null) {
      return [];
    }
    const shown3 = card("rv-llama-builds", "Builds for this computer");
    const intro = row2("Automatic choice for this computer: ", element("b", "rv-llama-automatic", now.automatic), ".");
    if (now.newest !== null) {
      intro.append(" Newest release: ", element("b", "rv-llama-newest", now.newest), ".");
    }
    shown3.append(intro);
    if (now.problem !== null) {
      shown3.append(row2(element("span", "rv-llama-problem", now.problem)));
    }
    const table2 = element("table", "rv-llama-table");
    for (const build of now.rows) {
      const line3 = element("tr", "rv-llama-build-row");
      line3.dataset["backend"] = build.backend;
      const name = element("td", "rv-llama-build-label", build.label);
      if (build.installed) {
        name.append(" ", element("span", "rv-llama-pill rv-llama-good", "installed"));
      }
      const action = element("td", "rv-llama-r");
      if (build.canSwitch) {
        action.append(button3("rv-llama-switch rv-llama-btn2", "Switch", () => act({ does: "switch", backend: build.backend }), view.busy));
      }
      line3.append(element("td", "rv-llama-key", build.backend), name, element("td", "rv-llama-size", build.size), action);
      table2.append(line3);
    }
    shown3.append(table2, ...question(view, "switch", act));
    return [shown3];
  }

  // src/parts/llama-cpp/read.ts
  var IDLE = { state: "idle", operation: null, message: null, toTag: null, reloadRequired: false, error: null, progress: null };
  var STATES = ["idle", "running", "success", "error"];
  var OPERATIONS = ["install", "update", "switch"];
  var GITHUB = "https://github.com/";
  function fields(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value : void 0;
  }
  function text2(value) {
    return typeof value === "string" ? value : null;
  }
  function count(value) {
    return typeof value === "number" && Number.isInteger(value) && value >= 0 ? value : null;
  }
  function oneOf(value, known) {
    return known.find((one) => one === value) ?? null;
  }
  function readJob(value) {
    const job = fields(value);
    if (job === void 0) {
      return IDLE;
    }
    const progress = job.progress;
    return {
      state: oneOf(job.state, STATES) ?? "idle",
      operation: oneOf(job.operation, OPERATIONS),
      message: text2(job.message),
      toTag: text2(job.to_tag),
      reloadRequired: job.reload_required === true,
      error: text2(job.error),
      progress: typeof progress === "number" && Number.isFinite(progress) ? Math.min(1, Math.max(0, progress)) : null
    };
  }
  function readUpdate(value) {
    const answer = fields(value);
    if (answer === void 0) {
      return void 0;
    }
    return {
      source: text2(answer.source) ?? "none",
      reason: text2(answer.reason),
      installedTag: text2(answer.installed_tag),
      backend: text2(answer.backend),
      latestTag: text2(answer.latest_tag),
      updateAvailable: answer.update_available === true,
      ageDays: count(answer.age_days),
      updateSize: count(answer.update_size_bytes),
      error: text2(answer.error),
      job: readJob(answer.job)
    };
  }
  function readOption(value) {
    const option = fields(value);
    const backend = text2(option?.backend);
    if (option === void 0 || backend === null || backend === "") {
      return void 0;
    }
    return {
      backend,
      available: option.available === true,
      reason: text2(option.unavailable_reason),
      tag: text2(option.release_tag) ?? "",
      asset: text2(option.asset),
      size: count(option.download_size_bytes)
    };
  }
  function readBuilds(value) {
    const answer = fields(value);
    if (answer === void 0) {
      return void 0;
    }
    const options = Array.isArray(answer.options) ? answer.options : [];
    return {
      source: text2(answer.source) ?? "none",
      backend: text2(answer.backend),
      automatic: text2(answer.automatic) ?? "auto",
      options: options.map(readOption).filter((option) => option !== void 0),
      error: text2(answer.error),
      job: readJob(answer.job)
    };
  }
  function github(url) {
    return typeof url === "string" && url.startsWith(GITHUB) ? url : null;
  }
  function readChange(value) {
    const change2 = fields(value);
    const summary = text2(change2?.summary);
    if (change2 === void 0 || summary === null) {
      return void 0;
    }
    const links = Array.isArray(change2.links) ? change2.links : [];
    return {
      summary,
      links: links.flatMap((link) => {
        const label = text2(fields(link)?.label);
        return label === null ? [] : [{ label, url: github(fields(link)?.url) }];
      })
    };
  }
  function readNotes(value) {
    const answer = fields(value);
    if (answer === void 0) {
      return void 0;
    }
    const changes2 = Array.isArray(answer.changes) ? answer.changes : [];
    return {
      matched: answer.matched === true,
      changes: changes2.map(readChange).filter((change2) => change2 !== void 0),
      total: count(answer.total_changes) ?? 0,
      truncated: answer.truncated === true,
      releaseUrl: github(answer.release_url),
      error: text2(answer.error)
    };
  }
  function readRefusal2(value) {
    const error = fields(fields(value)?.error);
    const message = text2(error?.message);
    return message === null ? void 0 : { code: text2(error?.code) ?? "", message };
  }

  // src/parts/llama-cpp/words.ts
  var LATER_ENGINES = "More engines are planned: SGLang, vLLM and AMD's NPU engine. They are coming in a later version.";
  var LABELS = {
    auto: "Automatic (recommended)",
    cpu: "Processor only",
    cuda: "NVIDIA (CUDA)",
    rocm: "AMD (ROCm)",
    vulkan: "Vulkan (any graphics card)",
    metal: "Apple (Metal)"
  };
  var CUDA_VERSION = /-cuda-(\d+(?:\.\d+)*)-/;
  function buildLabel(backend, asset = null) {
    const version = backend === "cuda" ? asset?.match(CUDA_VERSION)?.[1] : void 0;
    return version === void 0 ? LABELS[backend] ?? backend : `NVIDIA (CUDA ${version})`;
  }
  function sizeText(bytes) {
    if (bytes >= 1e9) {
      return `${(bytes / 1e9).toFixed(2)} GB`;
    }
    const mb = bytes / 1e6;
    return `${mb < 1 ? mb.toFixed(1) : Math.round(mb).toString()} MB`;
  }
  function ageText(days) {
    if (days === null) {
      return null;
    }
    if (days === 0) {
      return "installed today";
    }
    return days === 1 ? "installed 1 day ago" : `installed ${days} days ago`;
  }
  var LARGE_BYTES = 1e9;
  function isLarge(bytes) {
    return bytes !== null && bytes > LARGE_BYTES;
  }
  function largeQuestion(bytes) {
    return `This build is a large download (${sizeText(bytes)}). Download it?`;
  }
  var FORCE_QUESTION = "A model is answering now. Updating stops it and cuts off its reply. Update anyway?";
  var REPLACE_QUESTION = "The llama.cpp folder already holds other files. Installing replaces what is there now. Go on?";
  function jobTitle(operation) {
    switch (operation) {
      case "install":
        return "Installing llama.cpp";
      case "update":
        return "Updating llama.cpp";
      case "switch":
        return "Switching llama.cpp";
      default:
        return "llama.cpp";
    }
  }
  function outcome(job) {
    if (job.state === "error") {
      const lines2 = [job.message, job.error].filter((line3) => line3 !== null && line3 !== "");
      return { kind: "error", lines: lines2.length > 0 ? lines2 : ["The llama.cpp job failed."] };
    }
    const tag = job.toTag === null ? "llama.cpp" : `llama.cpp ${job.toTag}`;
    if (job.reloadRequired) {
      return { kind: "ok", lines: [`${tag} is in place. Load your models again to use it.`] };
    }
    return { kind: "ok", lines: [job.operation === "install" ? `${tag} is installed.` : `${tag} is in place.`] };
  }
  function sourceText(source) {
    return source === "path" ? "A llama-server found on PATH is used. The Gateway has no llama.cpp install of its own." : "No llama.cpp was found. Local models cannot load until one is installed.";
  }
  function moreText(more) {
    return `and ${more} more change${more === 1 ? "" : "s"}, not shown`;
  }

  // src/parts/llama-cpp/controller.ts
  var JOB_EVERY_MS = 1e3;
  var SKIPPED_TICKS = 5;
  var WHERE = { update: "update", install: "install", backend: "switch" };
  var NOTES_FAILED = { items: [], more: null, problem: "What’s new could not be read." };
  function openLlama(deps, show2) {
    let open = true;
    let update;
    let builds;
    let notes;
    let notesAsked = false;
    let notesOpen = false;
    let pick2 = "auto";
    let pending2 = null;
    let ask = null;
    let sending = false;
    let job = null;
    let ended = null;
    let polling;
    let follows = 0;
    let asked2 = 0;
    let used = 0;
    let asking = false;
    let skipped = 0;
    const source = () => update?.source ?? builds?.source;
    const label = (backend) => buildLabel(backend, builds?.options.find((option) => option.backend === backend)?.asset ?? null);
    const sizeOf2 = (call2) => {
      if (call2.route === "update") {
        return update?.updateSize ?? null;
      }
      const wanted = call2.backend === null || call2.backend === "auto" ? builds?.automatic : call2.backend;
      return builds?.options.find((option) => option.backend === wanted)?.size ?? null;
    };
    function render() {
      if (!open) {
        return;
      }
      show2(view());
    }
    function view() {
      const from = source();
      const busy = job !== null || sending;
      return {
        known: update !== void 0 || builds !== void 0,
        busy,
        job: job === null ? null : { title: jobTitle(job.operation), percent: Math.round((job.progress ?? 0) * 100), message: job.message ?? "" },
        outcome: ended,
        installed: from === "own" && update !== void 0 ? installedView(update) : null,
        install: from === "path" || from === "none" ? installView(from) : null,
        unmanaged: from === "config_file" || from === "env" ? update?.reason ?? null : null,
        builds: from === "own" && builds !== void 0 ? buildsView(builds) : null,
        question: questionView(),
        notes: !notesOpen || notes === void 0 ? null : notes === "failed" ? NOTES_FAILED : notesView(notes)
      };
    }
    function installedView(now) {
      const size3 = now.updateSize === null ? "" : ` (${sizeText(now.updateSize)})`;
      const available = now.updateAvailable && now.latestTag !== null;
      return {
        tag: now.installedTag ?? "",
        build: now.backend === null ? "" : label(now.backend),
        age: ageText(now.ageDays),
        update: available ? `Update available: ${now.latestTag}${size3}` : null,
        upToDate: !available && now.latestTag !== null && now.error === null,
        updateButton: available ? `Update to ${now.latestTag}` : null,
        notesButton: available ? notesOpen ? "Hide" : "What’s new" : null,
        problem: now.error === null ? null : `Could not check for an update: ${now.error}`
      };
    }
    function installView(from) {
      const offered = (builds?.options ?? []).filter((option) => option.available).map((option) => option.backend);
      return {
        text: sourceText(from),
        choices: ["auto", ...offered].map((value) => ({ value, label: label(value) })),
        pick: pick2
      };
    }
    function buildsView(now) {
      return {
        automatic: label(now.automatic),
        newest: now.options[0]?.tag ?? update?.latestTag ?? null,
        rows: now.options.map((option) => ({
          backend: option.backend,
          label: buildLabel(option.backend, option.asset),
          installed: option.backend === now.backend,
          size: option.available ? option.size === null ? "" : sizeText(option.size) : option.reason ?? "",
          canSwitch: option.available && option.backend !== now.backend
        })),
        problem: now.error
      };
    }
    function questionView() {
      if (pending2 === null || ask === null) {
        return null;
      }
      const where = WHERE[pending2.route];
      switch (ask) {
        case "large":
          return { where, text: largeQuestion(sizeOf2(pending2) ?? 0), yes: "Download", danger: false };
        case "force":
          return { where, text: FORCE_QUESTION, yes: "Update anyway", danger: true };
        default:
          return { where, text: REPLACE_QUESTION, yes: "Replace and install", danger: true };
      }
    }
    function notesView(now) {
      const more = now.total - now.changes.length;
      return {
        items: now.changes.map((change2) => ({ tag: change2.links[0]?.label ?? null, summary: change2.summary, url: change2.links[0]?.url ?? null })),
        more: more > 0 ? moreText(more) : null,
        problem: now.changes.length === 0 && now.error !== null ? NOTES_FAILED.problem : null
      };
    }
    function follow() {
      if (polling === void 0) {
        follows += 1;
        asking = false;
        skipped = 0;
        polling = deps.every(JOB_EVERY_MS, poll);
      }
    }
    function unfollow() {
      polling?.();
      polling = void 0;
      follows += 1;
    }
    async function poll() {
      if (asking && skipped < SKIPPED_TICKS) {
        skipped += 1;
        return;
      }
      const mine = follows;
      asked2 += 1;
      const number = asked2;
      asking = true;
      skipped = 0;
      const now = readUpdate(await deps.get("update"));
      if (!open || mine !== follows || number < used) {
        return;
      }
      if (number === asked2) {
        asking = false;
      }
      if (now === void 0) {
        return;
      }
      used = number;
      update = now;
      if (now.job.state === "running") {
        job = now.job;
      } else if (job !== null) {
        ended = now.job.state === "idle" ? null : outcome(now.job);
        job = null;
        unfollow();
        notes = void 0;
        notesAsked = false;
        notesOpen = false;
        void askBuilds();
      }
      render();
    }
    async function askBuilds() {
      const now = readBuilds(await deps.get("backend"));
      if (open && now !== void 0) {
        builds = now;
        render();
      }
    }
    async function askNotes() {
      notesAsked = true;
      notes = void 0;
      const now = readNotes(await deps.get("notes"));
      if (!open) {
        return;
      }
      notes = now ?? "failed";
      notesAsked = now !== void 0;
      render();
    }
    function step() {
      if (pending2 === null) {
        return;
      }
      if (pending2.flags.confirm_large !== true && isLarge(sizeOf2(pending2))) {
        ask = "large";
        render();
        return;
      }
      ask = null;
      void send2(pending2);
    }
    async function send2(call2) {
      sending = true;
      ended = null;
      render();
      const body = call2.backend === null ? { ...call2.flags } : { backend: call2.backend, ...call2.flags };
      const answer = await deps.post(call2.route, JSON.stringify(body));
      sending = false;
      if (!open) {
        return;
      }
      if (answer === null) {
        pending2 = null;
      } else if (!answer.ok) {
        refusedWith(call2, answer.code, answer.message);
      } else {
        pending2 = null;
        started(answer.value);
      }
      render();
    }
    function refusedWith(call2, code, message) {
      if (call2.route === "update" && code === "model_busy" && call2.flags.force !== true) {
        ask = "force";
      } else if (call2.route === "install" && code === "llama_folder_not_empty" && call2.flags.replace !== true) {
        ask = "replace";
      } else {
        pending2 = null;
        deps.notify("error", message);
      }
    }
    function started(value) {
      const fields3 = value !== null && typeof value === "object" ? value : {};
      if (fields3["started"] !== true) {
        const message = fields3["message"] ?? fields3["reason"];
        const kind2 = fields3["reason"] === "llama_backend_selected" ? "success" : "error";
        deps.notify(kind2, typeof message === "string" ? message : "llama.cpp was not changed.");
        return;
      }
      const now = readJob(fields3["job"]);
      job = now.state === "running" ? now : { ...now, state: "running" };
      follow();
    }
    function begin(route, backend) {
      if (job !== null || sending) {
        return;
      }
      pending2 = { route, backend, flags: {} };
      step();
    }
    void Promise.all([deps.get("update"), deps.get("backend")]).then(([first, second]) => {
      if (!open) {
        return;
      }
      if (asked2 === 0) {
        update = readUpdate(first);
      }
      builds = readBuilds(second);
      if (asked2 === 0 && job === null && update?.job.state === "running") {
        job = update.job;
        follow();
      }
      render();
    });
    render();
    return {
      press(press) {
        if (!open) {
          return;
        }
        switch (press.does) {
          case "update":
            begin("update", null);
            break;
          case "install":
            begin("install", pick2);
            break;
          case "switch":
            begin("backend", press.backend);
            break;
          case "pick":
            pick2 = press.backend;
            render();
            break;
          case "notes":
            notesOpen = !notesOpen;
            if (notesOpen && !notesAsked) {
              void askNotes();
            }
            render();
            break;
          case "yes":
            if (pending2 !== null && ask !== null) {
              const flag = ask === "large" ? "confirm_large" : ask;
              pending2 = { ...pending2, flags: { ...pending2.flags, [flag]: true } };
              step();
            }
            break;
          default:
            pending2 = null;
            ask = null;
            render();
        }
      },
      stop() {
        open = false;
        unfollow();
      }
    };
  }

  // src/parts/llama-cpp/draw.ts
  var GETS = {
    update: "/admin/llama/update",
    backend: "/admin/llama/backend",
    notes: "/admin/llama/release-notes"
  };
  var POSTS = {
    update: "/admin/llama/update",
    install: "/admin/llama/install",
    backend: "/admin/llama/backend"
  };
  var PAGE2 = {
    async get(route) {
      return report(await send("GET", GETS[route], null));
    },
    async post(route, body) {
      const answer = await send("POST", POSTS[route], body);
      const value = jsonOf(answer);
      if (value !== void 0) {
        return { ok: true, value };
      }
      if (answer !== void 0 && (answer.status === 400 || answer.status === 409)) {
        const refusal = readRefusal2(parsed(answer.body));
        if (refusal !== void 0) {
          return { ok: false, ...refusal };
        }
      }
      report(answer);
      return null;
    },
    every: (intervalMs, task) => every(intervalMs, task),
    notify
  };
  function place(host) {
    let shown3;
    return (key, draw17) => {
      const text8 = JSON.stringify(key);
      if (text8 !== shown3) {
        shown3 = text8;
        host.replaceChildren(...draw17());
      }
    };
  }
  function draw3(host) {
    const heading2 = element("h2", "rv-llama-heading", "llama.cpp");
    const note = element("p", "rv-llama-page-note", "The program that runs local models.");
    const job = element("div", "rv-llama-place");
    const main = element("div", "rv-llama-place");
    const builds = element("div", "rv-llama-place");
    const later = element("p", "rv-llama-later", LATER_ENGINES);
    host.append(heading2, note, job, main, builds, later);
    const places = { job: place(job), main: place(main), builds: place(builds) };
    const act = (press) => llama.press(press);
    const llama = openLlama(PAGE2, (view) => {
      places.job([view.job, view.outcome], () => jobCard(view));
      places.main([view.installed, view.install, view.unmanaged, view.question, view.notes, view.busy], () => mainCard(view, act));
      places.builds([view.builds, view.question, view.busy], () => buildsCard(view, act));
    });
    return () => llama.stop();
  }

  // src/parts/llama-cpp/register.ts
  registerPart({
    slot: "settings",
    key: "engines",
    label: "Engines",
    order: 30,
    modes: ["browser", "panel"],
    mount: draw3
  });

  // src/parts/notices/draw.ts
  function line2(className, role, text8) {
    const shown3 = element("div", `rv-notice ${className}`);
    shown3.setAttribute("role", role);
    shown3.append(element("span", "rv-notice-text", text8));
    return shown3;
  }
  function lines(now) {
    const drawn = [];
    if (now.restart !== null) {
      drawn.push(line2("rv-restart", "status", now.restart));
    }
    if (now.waiting !== null) {
      drawn.push(line2("rv-waiting", "status", now.waiting));
    }
    if (now.alert !== null) {
      drawn.push(line2("rv-signed-out", "alert", now.alert));
    } else if (now.unreachable) {
      drawn.push(line2("rv-unreachable", "alert", UNREACHABLE));
    }
    for (const notice of now.notices) {
      const shown3 = line2(notice.kind === "error" ? "rv-error" : "rv-success", notice.kind === "error" ? "alert" : "status", notice.text);
      const { link } = notice;
      if (link !== void 0) {
        const go = element("button", "rv-notice-link", `${link.label} →`);
        go.type = "button";
        go.addEventListener("click", () => {
          dismiss(notice);
          link.open();
        });
        shown3.append(go);
      }
      if (notice.aside !== void 0) {
        shown3.append(element("span", "rv-notice-aside", notice.aside));
      }
      const close = element("button", "rv-notice-close", "✕");
      close.type = "button";
      close.title = "Close";
      close.setAttribute("aria-label", "Close this notice");
      close.addEventListener("click", () => dismiss(notice));
      shown3.append(close);
      drawn.push(shown3);
    }
    return drawn;
  }
  function draw4(host) {
    host.classList.add("rv-notices");
    watch((now) => host.replaceChildren(...lines(now)));
  }

  // src/parts/notices/register.ts
  registerPart({
    slot: "screen.top",
    modes: ["browser", "panel"],
    alsoOnDocs: true,
    mount: draw4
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

  // src/core/mark.ts
  function markElement(mark2, className, size3) {
    const tile = element("span", className);
    tile.setAttribute("aria-hidden", "true");
    if (mark2.kind === "letters") {
      tile.append(element("span", "rv-prov-letters", mark2.text));
      return tile;
    }
    if (mark2.tile === "light") {
      tile.classList.add("rv-prov-light");
    }
    const image = element("img", mark2.rounded ? "rv-prov-logo rv-prov-rounded" : "rv-prov-logo");
    image.alt = "";
    image.width = size3;
    image.height = size3;
    image.src = mark2.file;
    tile.append(image);
    return tile;
  }

  // src/services/endpoints.ts
  var ENDPOINTS = "/admin/endpoints";
  var CONFIG2 = "/admin/config";
  var LIST_EVERY_MS2 = 5e3;
  function readRow4(value) {
    const row3 = loose(value);
    const id = filled(row3.id);
    if (id === null) {
      return void 0;
    }
    const status2 = row3.status;
    return {
      id,
      protocol: text(row3.protocol, ""),
      baseUrl: text(row3.base_url, ""),
      status: status2 === "set" || status2 === "reenter" ? status2 : "missing",
      hint: text(row3.hint, null),
      models: list(row3.models).flatMap((raw) => {
        const model = loose(raw);
        const name = filled(model.name);
        return name === null ? [] : [{ name, upstream: text(model.upstream, "") }];
      })
    };
  }
  function readEndpoints(value) {
    const reply = loose(value);
    const endpoints2 = reply.endpoints;
    if (!Array.isArray(endpoints2)) {
      return void 0;
    }
    const supported = {};
    for (const [id, protocol] of Object.entries(objectOf(reply.supported) ?? {})) {
      if (typeof protocol === "string") {
        supported[id] = protocol;
      }
    }
    return {
      known: true,
      revision: filled(reply.revision),
      supported,
      rows: endpoints2.map(readRow4).filter((row3) => row3 !== void 0)
    };
  }
  function endpointsStore(deps) {
    let asked2 = 0;
    let used = 0;
    const made2 = makeStore(
      { known: false, revision: null, supported: {}, rows: [] },
      () => deps.every(LIST_EVERY_MS2, () => ask(false))
    );
    async function ask(fresh) {
      asked2 += 1;
      const mine = asked2;
      const value = await deps.ask(fresh);
      if (value === void 0 || mine < used) {
        return;
      }
      const read2 = readEndpoints(value);
      if (read2 === void 0) {
        deps.unreadable();
        return;
      }
      used = mine;
      made2.set(read2);
    }
    async function stage(method, id, body) {
      if (made2.store.now().revision === null) {
        await ask(true);
      }
      const revision2 = made2.store.now().revision;
      if (revision2 === null) {
        return { kind: "failed" };
      }
      const path = `${ENDPOINTS}/${encodeURIComponent(id)}?revision=${encodeURIComponent(revision2)}`;
      const answer = method === "POST" ? await deps.send("POST", path, body) : await deps.send("DELETE", path, null);
      if (answer !== void 0 && answer.status === 200) {
        const next = filled(loose(jsonBody(answer)).revision);
        if (next !== null) {
          made2.set({ ...made2.store.now(), revision: next });
        }
        await Promise.all([deps.staged(), ask(true)]);
        return { kind: "staged" };
      }
      const refusal = readRefusal(answer);
      if (refusal === void 0) {
        deps.report(answer);
        return { kind: "failed" };
      }
      if (refusal.status === 412) {
        deps.stale();
        await ask(true);
        return { kind: "stale", message: STALE };
      }
      return { kind: "refused", refusal };
    }
    return {
      ...made2.store,
      refresh: () => ask(true),
      connect: (id, body) => stage("POST", id, JSON.stringify(body)),
      remove: (id) => stage("DELETE", id, null)
    };
  }
  var endpoints = endpointsStore({
    ask(fresh) {
      if (fresh) {
        forget(ENDPOINTS);
      }
      return get(ENDPOINTS);
    },
    send,
    report,
    every: (intervalMs, task) => every(intervalMs, task, ENDPOINTS),
    staged: () => changes.refresh(),
    stale() {
      void changes.refresh();
      void changes.review();
      askAgain(CONFIG2);
    },
    unreadable: () => notify("error", unreadable(200))
  });

  // src/services/secrets.ts
  var ENDPOINTS2 = "/admin/endpoints";
  var HF_TOKEN = "/admin/hf/token";
  var CONFIG3 = "/admin/config";
  var ENV = "/admin/env";
  var SEARCH_KEY = "tools.web_search.api_key";
  var SEARCH_KEY_PATH = ["tools", "web_search", "api_key"];
  function status(value) {
    return value === "set" || value === "reenter" ? value : "missing";
  }
  function reference(value) {
    const name = typeof value === "string" ? /^\$\{([^{}$]+)\}$/.exec(value)?.[1] : void 0;
    return name ?? null;
  }
  function secretRow(kind2, id, value, more = {}) {
    const fields3 = loose(value);
    const read2 = status(fields3.status);
    return {
      kind: kind2,
      id,
      status: read2,
      hint: text(fields3.hint, null),
      models: [],
      variable: null,
      byEnvironment: false,
      savedKept: false,
      offer: read2 === "missing" ? "add" : "replace",
      ...more
    };
  }
  function connectionRows(answer, config) {
    const written = /* @__PURE__ */ new Map();
    for (const entry of list(at(config, "endpoint"))) {
      const id = filled(at(entry, "id"));
      if (id !== null) {
        written.set(id, reference(at(entry, "api_key")));
      }
    }
    return list(loose(answer).endpoints).flatMap((endpoint) => {
      const id = filled(loose(endpoint).id);
      if (id === null) {
        return [];
      }
      const models = list(loose(endpoint).models).flatMap((model) => {
        const name = filled(at(model, "name"));
        return name === null ? [] : [name];
      });
      return [secretRow("connection", id, endpoint, { models, variable: written.get(id) ?? null })];
    });
  }
  function hfRow(answer, config) {
    const token = loose(answer);
    if (objectOf(answer) === void 0 || token.status === void 0) {
      return [];
    }
    const byEnvironment = token.source === "environment";
    const more = {
      variable: reference(at(at(config, "hf"), "token")),
      byEnvironment,
      savedKept: byEnvironment && status(token.stored) !== "missing"
    };
    return [secretRow("hf", "hf", answer, byEnvironment ? { ...more, offer: null } : more)];
  }
  function searchRow(answer) {
    const reply = loose(answer);
    const config = reply.config;
    const section = objectOf(at(at(config, "tools"), "web_search"));
    if (section === void 0) {
      return [];
    }
    const entry = at(reply.settings, SEARCH_KEY);
    return [secretRow("web_search", "web_search", entry, { variable: reference(section["api_key"]) })];
  }
  function envRows(answer) {
    return list(loose(answer).variables).flatMap((raw) => {
      const variable = loose(raw);
      const name = filled(variable.name);
      if (name === null) {
        return [];
      }
      return [
        {
          name,
          set: variable.set === true,
          hint: text(variable.hint, null),
          usedBy: list(variable.used_by).filter((one) => typeof one === "string")
        }
      ];
    });
  }
  function readSecrets(answers3) {
    const config = loose(answers3.config).config;
    return {
      rows: [...connectionRows(answers3.endpoints, config), ...hfRow(answers3.hfToken, config), ...searchRow(answers3.config)],
      variables: envRows(answers3.env),
      hfRevision: filled(loose(answers3.hfToken).revision)
    };
  }
  function withoutKey(rows3) {
    return rows3.filter((row3) => row3.status === "missing" && row3.offer !== null);
  }
  function secretsService(deps) {
    async function stage(route, target, method, body, known) {
      const revision2 = known ?? filled(loose(await deps.ask(route, true)).revision);
      if (revision2 === null) {
        return { kind: "failed" };
      }
      const query = `?revision=${encodeURIComponent(revision2)}`;
      const answer = method === "POST" ? await deps.send("POST", `${ENDPOINTS2}/${encodeURIComponent(target)}${query}`, body) : method === "PUT" ? await deps.send("PUT", `${HF_TOKEN}${query}`, body) : await deps.send("DELETE", `${HF_TOKEN}${query}`, null);
      if (answer !== void 0 && answer.status === 200) {
        await deps.staged();
        return { kind: "staged" };
      }
      const refusal = readRefusal(answer);
      if (refusal === void 0) {
        deps.report(answer);
        return { kind: "failed" };
      }
      if (refusal.status === 412) {
        deps.stale();
        return { kind: "stale", message: STALE };
      }
      return { kind: "refused", refusal };
    }
    return {
      async load() {
        const [endpointsAnswer, hfToken, config, env] = await Promise.all([
          deps.ask(ENDPOINTS2, false),
          deps.ask(HF_TOKEN, false),
          deps.ask(CONFIG3, false),
          deps.ask(ENV, false)
        ]);
        return readSecrets({ endpoints: endpointsAnswer, hfToken, config, env });
      },
      saveKey(row3, key, hfRevision) {
        const trimmed = key.trim();
        if (trimmed === "" || trimmed === "***") {
          return Promise.resolve({ kind: "empty" });
        }
        switch (row3.kind) {
          case "connection":
            return stage(ENDPOINTS2, row3.id, "POST", JSON.stringify({ api_key: key }), null);
          case "hf":
            return stage(HF_TOKEN, "", "PUT", JSON.stringify({ token: key }), hfRevision);
          case "web_search":
            return deps.stageSetting(SEARCH_KEY_PATH, () => key);
        }
      },
      removeHfToken: (hfRevision) => stage(HF_TOKEN, "", "DELETE", null, hfRevision)
    };
  }
  var secrets = secretsService({
    ask(path, fresh) {
      if (fresh) {
        forget(path);
      }
      return get(path);
    },
    send,
    report,
    stageSetting: (path, change2) => settings.stage(path, change2),
    async staged() {
      forget(HF_TOKEN);
      askAgain(CONFIG3);
      await Promise.all([changes.refresh(), endpoints.refresh()]);
    },
    stale() {
      forget(HF_TOKEN);
      void changes.refresh();
      void changes.review();
      askAgain(CONFIG3);
    }
  });

  // src/parts/secrets/words.ts
  var TITLE = "API Keys";
  var NOTE = "API keys for online providers and services. The Gateway keeps them encrypted and never shows them again.";
  var BOX_HINT = "The key goes straight to the Gateway, which keeps it encrypted. This page never shows it again.";
  var EMPTY = "Type or paste the key first.";
  var ALL_SET = "Every row has a key.";
  var HF_BY_ENVIRONMENT = "Set by the environment variable HF_TOKEN";
  var HF_SAVED_KEPT = "A saved token is kept but not used while HF_TOKEN is set";
  function rowName(row3) {
    switch (row3.kind) {
      case "connection":
        return row3.id;
      case "hf":
        return "Hugging Face token";
      case "web_search":
        return "Web search key";
    }
  }
  function subline(row3) {
    if (row3.hint !== null) {
      return { text: row3.hint, mono: true };
    }
    if (row3.kind === "connection") {
      return { text: `Serves ${row3.models.length === 0 ? "nothing yet" : row3.models.join(", ")}`, mono: false };
    }
    return { text: "", mono: false };
  }
  function chip(row3, staged) {
    if (staged) {
      return { text: "Waiting for Apply", tone: "staged" };
    }
    switch (row3.status) {
      case "set":
        return { text: "Key set", tone: "set" };
      case "reenter":
        return { text: "Enter again", tone: "again" };
      case "missing":
        return { text: "No key", tone: "none" };
    }
  }
  function offer(row3) {
    if (row3.byEnvironment || row3.offer === null) {
      return { kind: "note", text: HF_BY_ENVIRONMENT };
    }
    if (row3.variable !== null) {
      return { kind: "note", text: `From the environment variable ${row3.variable}` };
    }
    return {
      kind: "buttons",
      label: row3.offer === "add" ? "＋ Add key" : "Replace",
      remove: row3.kind === "hf" && row3.status !== "missing"
    };
  }
  function boxLabel(row3) {
    return `${row3.status === "missing" ? "New key" : "Replacement key"} for ${rowName(row3)}`;
  }
  function markLetters(row3) {
    if (row3.kind === "hf") {
      return "HF";
    }
    if (row3.kind === "web_search") {
      return "WS";
    }
    return (row3.id.match(/[\p{L}\p{N}]/gu) ?? []).slice(0, 2).join("").toUpperCase();
  }
  function rowKey(row3) {
    return `${row3.kind}:${row3.id}`;
  }

  // src/parts/secrets/draw.ts
  function outcomeMessage(outcome2) {
    switch (outcome2.kind) {
      case "staged":
      case "unchanged":
        return null;
      case "empty":
        return EMPTY;
      case "stale":
        return outcome2.message;
      case "refused":
        return outcome2.refusal.message;
      case "failed":
        return "The key was not saved.";
    }
  }
  function draw5(host) {
    const place2 = element("div", "rv-secrets");
    host.append(place2);
    const view = { secrets: null, open: null, boxMessage: null, picker: false, staged: /* @__PURE__ */ new Set(), busy: false };
    let closed = false;
    const input = element("input", "rv-sec-box");
    input.type = "text";
    input.id = "rv-sec-key";
    input.autocomplete = "off";
    input.spellcheck = false;
    input.placeholder = "Paste the key";
    input.setAttribute("autocapitalize", "off");
    input.setAttribute("autocorrect", "off");
    input.addEventListener("keydown", (event) => {
      const row3 = openRow();
      if (event.key === "Enter" && !view.busy && row3 !== void 0) {
        event.preventDefault();
        void save2(row3);
      }
    });
    const openRow = () => view.secrets?.rows.find((row3) => rowKey(row3) === view.open);
    const reload = async () => {
      const read2 = await secrets.load();
      if (!closed) {
        view.secrets = read2;
        render();
      }
    };
    const save2 = async (row3) => {
      view.busy = true;
      render();
      let outcome2 = { kind: "failed" };
      try {
        outcome2 = await secrets.saveKey(row3, input.value, view.secrets?.hfRevision ?? null);
      } finally {
        if (outcome2.kind !== "stale") {
          input.value = "";
        }
        view.busy = false;
      }
      view.boxMessage = outcomeMessage(outcome2);
      if (outcome2.kind === "staged") {
        view.staged.add(rowKey(row3));
        view.open = null;
        view.picker = false;
      }
      if (outcome2.kind === "staged" || outcome2.kind === "stale") {
        await reload();
        return;
      }
      render();
    };
    const removeHf = async () => {
      view.busy = true;
      const outcome2 = await secrets.removeHfToken(view.secrets?.hfRevision ?? null);
      view.busy = false;
      if (outcome2.kind === "staged") {
        view.staged.add("hf:hf");
      } else if (outcome2.kind === "refused" || outcome2.kind === "stale") {
        notify("error", outcome2.kind === "refused" ? outcome2.refusal.message : outcome2.message);
      }
      await reload();
    };
    const openBox = (row3) => {
      if (view.open !== rowKey(row3)) {
        input.value = "";
      }
      view.open = rowKey(row3);
      view.boxMessage = null;
      render();
      input.focus();
    };
    const keyBox = (row3) => {
      const box = element("div", "rv-sec-keybox");
      const label = element("label", "rv-sec-flabel", boxLabel(row3));
      label.htmlFor = input.id;
      box.append(label, input);
      if (view.boxMessage !== null) {
        const message = element("div", "rv-sec-ferr", view.boxMessage);
        message.setAttribute("role", "alert");
        box.append(message);
      }
      box.append(element("div", "rv-sec-fhint", BOX_HINT));
      const buttons = element("div", "rv-sec-ebtns");
      const saveButton = element("button", "rv-sec-btn", "Save");
      saveButton.type = "button";
      saveButton.disabled = view.busy;
      saveButton.addEventListener("click", () => void save2(row3));
      const cancel = element("button", "rv-sec-btn2", "Cancel");
      cancel.type = "button";
      cancel.disabled = view.busy;
      cancel.addEventListener("click", () => {
        input.value = "";
        view.open = null;
        view.boxMessage = null;
        render();
      });
      buttons.append(saveButton, cancel);
      box.append(buttons);
      return box;
    };
    const removeButton = () => {
      const button14 = element("button", "rv-sec-danger", "Remove");
      button14.type = "button";
      button14.disabled = view.busy;
      button14.addEventListener("click", () => void removeHf());
      return button14;
    };
    const rowElement4 = (row3) => {
      const key = rowKey(row3);
      const item2 = element("div", "rv-sec-row");
      item2.dataset["row"] = key;
      const info2 = element("div", "rv-sec-info");
      info2.append(element("div", "rv-sec-name", rowName(row3)));
      const under = subline(row3);
      if (under.text !== "") {
        info2.append(element("div", under.mono ? "rv-sec-sub rv-sec-mono" : "rv-sec-sub", under.text));
      }
      const actions = element("div", "rv-sec-actions");
      const shown3 = chip(row3, view.staged.has(key));
      actions.append(element("span", `rv-sec-chip rv-sec-chip-${shown3.tone}`, shown3.text));
      const offered = offer(row3);
      if (offered.kind === "note") {
        actions.append(element("span", "rv-sec-envnote", offered.text));
      } else {
        const button14 = element("button", offered.label === "Replace" ? "rv-sec-btn2" : "rv-sec-btn", offered.label);
        button14.type = "button";
        button14.addEventListener("click", () => openBox(row3));
        actions.append(button14);
        if (offered.remove && !view.staged.has(key)) {
          actions.append(removeButton());
        }
      }
      item2.append(markElement({ kind: "letters", text: markLetters(row3) }, "rv-prov-mark", 20), info2, actions);
      if (row3.savedKept) {
        const kept = element("div", "rv-sec-kept", HF_SAVED_KEPT);
        kept.append(removeButton());
        item2.append(kept);
      }
      if (view.open === key) {
        item2.append(keyBox(row3));
      }
      return item2;
    };
    const envTable = (read2) => {
      const table2 = element("table", "rv-sec-env");
      const head2 = element("tr", "");
      for (const title of ["Name", "Set", "Hint", "Used by"]) {
        head2.append(element("th", "", title));
      }
      table2.append(head2);
      for (const variable of read2.variables) {
        const line3 = element("tr", "");
        line3.append(
          element("td", "rv-sec-mono rv-sec-envname", variable.name),
          element("td", "", variable.set ? "Yes" : "No"),
          element("td", "rv-sec-mono", variable.hint ?? "—"),
          element("td", "rv-sec-mono", variable.usedBy.length === 0 ? "Nothing" : variable.usedBy.join(", "))
        );
        table2.append(line3);
      }
      return table2;
    };
    function render() {
      if (closed) {
        return;
      }
      const read2 = view.secrets;
      const parts2 = [element("h2", "rv-sec-title", TITLE), element("p", "rv-sec-note", NOTE)];
      const add = element("button", "rv-sec-btn2 rv-sec-add", "＋ Add a key");
      add.type = "button";
      add.setAttribute("aria-expanded", String(view.picker));
      add.addEventListener("click", () => {
        view.picker = !view.picker;
        render();
      });
      parts2.push(add);
      if (read2 === null) {
        parts2.push(element("p", "rv-sec-note", "Reading the keys…"));
        place2.replaceChildren(...parts2);
        return;
      }
      if (view.picker) {
        const picker = element("div", "rv-sec-picker");
        const missing = withoutKey(read2.rows).filter((row3) => !view.staged.has(rowKey(row3)));
        if (missing.length === 0) {
          picker.append(element("div", "rv-sec-pick rv-sec-pick-none", ALL_SET));
        }
        for (const row3 of missing) {
          const pick2 = element("button", "rv-sec-pick", rowName(row3));
          pick2.type = "button";
          pick2.addEventListener("click", () => openBox(row3));
          picker.append(pick2);
        }
        parts2.push(picker);
      }
      const rows3 = element("div", "rv-sec-rows");
      rows3.append(...read2.rows.map(rowElement4));
      parts2.push(rows3);
      if (read2.variables.length > 0) {
        parts2.push(element("h3", "rv-sec-subtitle", "The .env file (read only)"), envTable(read2));
      }
      place2.replaceChildren(...parts2);
    }
    render();
    void reload();
    const cleanup = makeCleanup();
    cleanup.watch(changes, (now) => {
      if (now.known && !now.dirty && view.staged.size > 0) {
        view.staged.clear();
        void reload();
      }
    });
    return () => {
      closed = true;
      cleanup.run();
      input.value = "";
    };
  }

  // src/parts/secrets/register.ts
  registerPart({
    slot: "settings",
    // `#/settings/api-keys` is this screen's address only (decision 624):
    // `/admin/api-keys` and `api-keys.toml` are Security's named keys, not
    // this screen, whose routes stay `/admin/secrets` and the others of S-20.23.
    key: "api-keys",
    label: TITLE,
    order: 40,
    modes: ["browser", "panel"],
    mount: draw5
  });

  // src/services/security.ts
  var CONFIG4 = "/admin/config";
  var PENDING3 = "/admin/config-pending";
  var API_KEYS = "/admin/api-keys";
  var ORIGINS = "server.cors_origins";
  var TUNNEL = "server.public_tunnel";
  var ORIGINS_PATH = ["server", "cors_origins"];
  var TUNNEL_PATH = ["server", "public_tunnel"];
  function isOrigin(text8) {
    const rest2 = text8.startsWith("http://") ? text8.slice(7) : text8.startsWith("https://") ? text8.slice(8) : void 0;
    if (rest2 === void 0) {
      return false;
    }
    const colon = rest2.lastIndexOf(":");
    const split = colon >= 0 && !rest2.endsWith("]");
    const host = split ? rest2.slice(0, colon) : rest2;
    const port = split ? rest2.slice(colon + 1) : null;
    const bracketed = host.startsWith("[") && host.endsWith("]");
    const hostOk = host !== "" && (bracketed || !/[[\]:]/.test(host)) && /^[A-Za-z0-9\-.[\]:]+$/.test(host);
    const portOk = port === null || /^\+?[0-9]+$/.test(port) && Number(port) > 0 && Number(port) <= 65535;
    return hostOk && portOk;
  }
  function originProblem(text8) {
    return isOrigin(text8) ? null : `server.cors_origins: "${text8}" is not a website origin (scheme://host[:port], no path; "*" is not allowed)`;
  }
  function texts(value) {
    return list(value).filter((one) => typeof one === "string");
  }
  function tunnelState(value) {
    return value === "starting" || value === "running" || value === "failed" ? value : "off";
  }
  function stagedServer(pending2) {
    const reply = loose(pending2);
    if (reply.pending !== true) {
      return void 0;
    }
    return objectOf(at(reply.config, "server")) ?? {};
  }
  function readSecurity(config, pending2, mode2) {
    const entries2 = loose(config).settings;
    const origins = loose(at(entries2, ORIGINS));
    const tunnel = loose(at(entries2, TUNNEL));
    const server = stagedServer(pending2);
    const state2 = tunnelState(tunnel.state);
    return {
      origins: texts(origins.value),
      stagedOrigins: server === void 0 ? null : texts(server["cors_origins"]),
      publicAddress: {
        on: tunnel.value === true,
        staged: server === void 0 ? null : server["public_tunnel"] === true,
        state: state2,
        address: state2 === "running" ? filled(tunnel.address) : null,
        error: state2 === "running" ? null : text(tunnel.error, null),
        canTurnOn: mode2 === "browser"
      }
    };
  }
  function scope(value) {
    return value === "read" || value === "stage" ? value : "admin";
  }
  function keyRow(value) {
    const key = loose(value);
    const id = filled(key.id);
    if (id === null) {
      return void 0;
    }
    return {
      id,
      name: text(key.name, ""),
      hint: text(key.hint, ""),
      scope: scope(key.scope),
      createdAt: text(key.created_at, ""),
      expiresAt: filled(key.expires_at),
      expired: key.expired === true,
      lastUsedAt: filled(key.last_used_at)
    };
  }
  function readNamedKeys(value) {
    const keys = loose(value).keys;
    return Array.isArray(keys) ? keys.map(keyRow).filter((row3) => row3 !== void 0) : void 0;
  }
  var TURN_ON_IN_BROWSER = "Turn this on from Settings opened from the tray.";
  function securityService(deps) {
    function refused(answer) {
      const refusal = readRefusal(answer);
      if (refusal === void 0) {
        deps.report(answer);
        return { kind: "failed" };
      }
      return { kind: "refused", refusal };
    }
    return {
      async load() {
        const [config, pending2] = await Promise.all([deps.ask(CONFIG4, false), deps.ask(PENDING3, false)]);
        return readSecurity(config, pending2, deps.mode());
      },
      addOrigin(typed) {
        const origin = typed.trim();
        const problem = originProblem(origin);
        if (problem !== null) {
          return Promise.resolve({ kind: "invalid", message: problem });
        }
        return deps.stageSetting(ORIGINS_PATH, (current) => {
          const now = texts(current);
          return now.some((one) => one.toLowerCase() === origin.toLowerCase()) ? void 0 : [...now, origin];
        });
      },
      removeOrigin(origin) {
        return deps.stageSetting(ORIGINS_PATH, (current) => {
          const now = texts(current);
          return now.includes(origin) ? now.filter((one) => one !== origin) : void 0;
        });
      },
      setPublicAddress(on) {
        if (on && deps.mode() !== "browser") {
          return Promise.resolve({ kind: "panel", message: TURN_ON_IN_BROWSER });
        }
        return deps.stageSetting(TUNNEL_PATH, (current) => current === true === on ? void 0 : on);
      },
      async listKeys() {
        const value = await deps.ask(API_KEYS, true);
        return value === void 0 ? void 0 : readNamedKeys(value);
      },
      async createKey(key) {
        const body = JSON.stringify({ name: key.name, scope: key.scope, expires_at: key.expiresAt });
        const answer = await deps.send("POST", API_KEYS, body);
        if (answer === void 0 || answer.status < 200 || answer.status >= 300) {
          return refused(answer);
        }
        const made2 = jsonBody(answer);
        const row3 = keyRow(made2);
        const secret = filled(loose(made2).key);
        if (row3 === void 0 || secret === null) {
          deps.report({ status: answer.status, body: "", contentType: null });
          return { kind: "failed" };
        }
        return { kind: "created", key: secret, row: row3 };
      },
      async revokeKey(id) {
        const answer = await deps.send("DELETE", `${API_KEYS}/${encodeURIComponent(id)}`, null);
        return answer !== void 0 && answer.status === 200 ? { kind: "revoked" } : refused(answer);
      }
    };
  }
  var security = securityService({
    ask(path, fresh) {
      if (fresh) {
        forget(path);
      }
      return get(path);
    },
    send,
    report,
    stageSetting: (path, change2) => settings.stage(path, change2),
    mode: pageMode
  });

  // src/parts/security/words.ts
  var NOTE2 = "Who besides this computer may reach the Gateway, and with which keys. Trusting programs on this computer and the home network stay under Gateway.";
  var ORIGINS_NOTE = "Web apps at another address that may call the Gateway from a browser. They must always send a key; this computer's sign-in never applies to them. Changes take effect at Apply.";
  var NO_ORIGINS = "None: only this computer's own pages may call the Gateway from a browser.";
  var ORIGIN_PLACEHOLDER = "https://app.example.com or http://localhost:5173";
  function originRows(security2) {
    const staged = security2.stagedOrigins;
    const rows3 = security2.origins.map((origin) => ({
      origin,
      mark: staged !== null && !staged.includes(origin) ? "removed" : null
    }));
    for (const origin of staged ?? []) {
      if (!security2.origins.includes(origin)) {
        rows3.push({ origin, mark: "added" });
      }
    }
    return rows3;
  }
  function originChip(mark2) {
    return mark2 === "added" ? "Added, waiting for Apply" : mark2 === "removed" ? "Removed, waiting for Apply" : null;
  }
  var TUNNEL_NOTE = "A temporary address on the internet (through Cloudflare's free tunnel), so your models can be reached from anywhere. Off unless you turn it on. Every request through it needs an API key; this computer's sign-in never applies there.";
  var TUNNEL_WARNING = "Anyone who has this address and one of your keys can use your models and change your settings. The address changes each time the tunnel starts. The first time, the Gateway downloads Cloudflare's program (about 30 MB).";
  function stateWord(state2) {
    switch (state2) {
      case "starting":
        return "Starting…";
      case "running":
        return "Running";
      case "failed":
        return "Failed";
      case "off":
        return "Off";
    }
  }
  function tunnelView(address2) {
    const on = address2.staged ?? address2.on;
    const disabled = !on && !address2.canTurnOn;
    const title = disabled ? TURN_ON_IN_BROWSER : "";
    return {
      on,
      disabled,
      title,
      waiting: address2.staged !== null && address2.staged !== address2.on ? `Waiting for Apply: ${address2.staged ? "turn on" : "turn off"}.` : null,
      error: address2.error,
      address: address2.address,
      warning: on || address2.state !== "off" ? TUNNEL_WARNING : null,
      panel: address2.canTurnOn ? null : TURN_ON_IN_BROWSER
    };
  }
  var KEYS_NOTE = "Give each program its own key, with a power level and an expiry date. Revoking one leaves the others working. The Gateway's own key (the one Workshop uses) is not listed here and can't be revoked.";
  var SHOWN_ONCE = "Copy it now and give it to the program. You won't see it again.";
  var NO_KEYS = "No named keys yet.";
  var NAME_NEEDED = "Give the key a name (1 to 64 characters).";
  function scopeWord(scope2) {
    switch (scope2) {
      case "read":
        return "Read only";
      case "stage":
        return "Stage changes";
      case "admin":
        return "Full control";
    }
  }
  var SCOPE_CHOICES = [
    ["read", "Read only (read): look, chat, no changes"],
    ["stage", "Stage changes (stage): propose settings, never apply them or add keys"],
    ["admin", "Full control (admin): everything you can do"]
  ];
  var EXPIRY_CHOICES = [
    ["Never", null],
    ["In 30 days", 30],
    ["In 90 days", 90],
    ["In 1 year", 365]
  ];
  var DEFAULT_EXPIRY = "In 90 days";
  function expiresAt(days, now) {
    if (days === null) {
      return null;
    }
    return new Date(now.getTime() + days * 864e5).toISOString().replace(/\.\d{3}Z$/, "Z");
  }
  function revokeQuestion(name) {
    return `Revoke "${name}"? Any program using it stops working at once. This can't be undone; you can make a new key.`;
  }
  var two2 = (value) => String(value).padStart(2, "0");
  function when(text8, withTime = true) {
    const time = new Date(text8);
    if (text8 === "" || Number.isNaN(time.getTime())) {
      return text8;
    }
    const day = `${time.getFullYear()}-${two2(time.getMonth() + 1)}-${two2(time.getDate())}`;
    return withTime ? `${day} ${two2(time.getHours())}:${two2(time.getMinutes())}` : day;
  }
  function keyCells(row3) {
    return {
      name: row3.name,
      hint: row3.hint,
      scope: scopeWord(row3.scope),
      scopeCode: row3.scope,
      created: when(row3.createdAt),
      expires: row3.expiresAt === null ? "Never" : when(row3.expiresAt, false),
      expired: row3.expired,
      lastUsed: row3.lastUsedAt === null ? "Never" : when(row3.lastUsedAt)
    };
  }

  // src/parts/security/draw.ts
  function stagingMessage(outcome2) {
    switch (outcome2.kind) {
      case "staged":
      case "unchanged":
        return null;
      case "stale":
      case "invalid":
      case "panel":
        return outcome2.message;
      case "refused":
        return outcome2.refusal.problems[0]?.message ?? outcome2.refusal.message;
      case "failed":
        return "The change was not staged.";
    }
  }
  function button4(className, text8, onClick, disabled = false) {
    const made2 = element("button", className, text8);
    made2.type = "button";
    made2.disabled = disabled;
    made2.addEventListener("click", onClick);
    return made2;
  }
  function card2(title, note, ...head2) {
    const made2 = element("div", "rv-secu-card");
    const top = element("div", "rv-secu-head");
    top.append(element("span", "rv-secu-ctitle", title), ...head2);
    made2.append(top, element("p", "rv-secu-cnote", note));
    return made2;
  }
  function draw6(host) {
    const place2 = element("div", "rv-security");
    host.append(place2);
    const view = { security: null, keys: null, originMessage: null, tunnelMessage: null, form: false, formMessage: null, revoking: null, busy: false };
    let shown3 = null;
    let closed = false;
    const originInput = element("input", "rv-secu-input rv-secu-origin-in");
    originInput.type = "text";
    originInput.placeholder = ORIGIN_PLACEHOLDER;
    originInput.autocomplete = "off";
    originInput.spellcheck = false;
    originInput.setAttribute("aria-label", "Website to allow");
    originInput.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && !view.busy) {
        event.preventDefault();
        void addOrigin();
      }
    });
    const nameInput = element("input", "rv-secu-input rv-secu-name-in");
    nameInput.type = "text";
    nameInput.id = "rv-secu-name";
    nameInput.maxLength = 64;
    nameInput.autocomplete = "off";
    nameInput.placeholder = "for example: Harness on the desktop";
    const scopeSelect = element("select", "rv-secu-input rv-secu-scope-in");
    scopeSelect.id = "rv-secu-scope";
    for (const [value, label] of SCOPE_CHOICES) {
      const option = element("option", "", label);
      option.value = value;
      scopeSelect.append(option);
    }
    const expirySelect = element("select", "rv-secu-input rv-secu-exp-in");
    expirySelect.id = "rv-secu-exp";
    for (const [label] of EXPIRY_CHOICES) {
      const option = element("option", "", label);
      option.value = label;
      expirySelect.append(option);
    }
    const reloadSecurity = async (fresh = false) => {
      if (fresh) {
        forget(CONFIG4);
        forget(PENDING3);
      }
      const read2 = await security.load();
      if (!closed) {
        view.security = read2;
        render();
      }
    };
    const reloadKeys = async () => {
      const read2 = await security.listKeys();
      if (!closed) {
        view.keys = read2;
        render();
      }
    };
    const staging = async (run, slot) => {
      view.busy = true;
      render();
      const outcome2 = await run();
      view.busy = false;
      view[slot] = stagingMessage(outcome2);
      await reloadSecurity(true);
      return outcome2.kind === "staged" || outcome2.kind === "unchanged";
    };
    async function addOrigin() {
      if (await staging(() => security.addOrigin(originInput.value), "originMessage")) {
        originInput.value = "";
        render();
      }
    }
    const createKey = async () => {
      const name = nameInput.value.trim();
      if (name === "") {
        view.formMessage = NAME_NEEDED;
        render();
        return;
      }
      const days = EXPIRY_CHOICES.find(([label]) => label === expirySelect.value)?.[1] ?? null;
      view.busy = true;
      render();
      const outcome2 = await security.createKey({ name, scope: scopeSelect.value, expiresAt: expiresAt(days, /* @__PURE__ */ new Date()) });
      view.busy = false;
      if (closed) {
        return;
      }
      if (outcome2.kind === "created") {
        shown3 = { name: outcome2.row.name, key: outcome2.key };
        view.form = false;
        view.formMessage = null;
      } else {
        view.formMessage = outcome2.kind === "refused" ? outcome2.refusal.problems[0]?.message ?? outcome2.refusal.message : "The key was not made.";
      }
      await reloadKeys();
    };
    const revoke = async (id) => {
      view.busy = true;
      render();
      const outcome2 = await security.revokeKey(id);
      view.busy = false;
      view.revoking = null;
      if (outcome2.kind === "revoked") {
        notify("success", "Key revoked.");
      } else if (outcome2.kind === "refused") {
        notify("error", outcome2.refusal.message);
      }
      await reloadKeys();
    };
    const originsCard = (read2) => {
      const made2 = card2("Allowed websites", ORIGINS_NOTE);
      const list2 = element("div", "rv-secu-origins");
      const rows3 = originRows(read2);
      for (const row3 of rows3) {
        const line3 = element("div", `rv-secu-origin${row3.mark === null ? "" : ` rv-secu-origin-${row3.mark}`}`);
        line3.dataset["origin"] = row3.origin;
        line3.append(element("span", "rv-secu-o", row3.origin));
        const chip3 = originChip(row3.mark);
        if (chip3 !== null) {
          line3.append(element("span", "rv-secu-chip rv-secu-chip-staged", chip3));
        }
        if (row3.mark !== "removed") {
          line3.append(button4("rv-secu-x", "Remove", () => void staging(() => security.removeOrigin(row3.origin), "originMessage"), view.busy));
        }
        list2.append(line3);
      }
      if (rows3.length === 0) {
        list2.append(element("div", "rv-secu-none", NO_ORIGINS));
      }
      const add = element("div", "rv-secu-addline");
      add.append(originInput, button4("rv-sec-btn", "Add", () => void addOrigin(), view.busy));
      made2.append(list2, add);
      if (view.originMessage !== null) {
        const message = element("div", "rv-secu-err", view.originMessage);
        message.setAttribute("role", "alert");
        made2.append(message);
      }
      return made2;
    };
    const tunnelCard = (read2) => {
      const shownCard = tunnelView(read2.publicAddress);
      const state2 = read2.publicAddress.state;
      const toggle2 = element("button", `rv-secu-switch${shownCard.on ? " rv-secu-on" : ""}`);
      toggle2.type = "button";
      toggle2.setAttribute("role", "switch");
      toggle2.setAttribute("aria-checked", String(shownCard.on));
      toggle2.setAttribute("aria-label", "Public address");
      toggle2.disabled = shownCard.disabled || view.busy;
      if (shownCard.title !== "") {
        toggle2.title = shownCard.title;
      }
      toggle2.addEventListener("click", () => void staging(() => security.setPublicAddress(!shownCard.on), "tunnelMessage"));
      const made2 = card2("Public address", TUNNEL_NOTE, element("span", `rv-secu-state rv-secu-state-${state2}`, stateWord(state2)), toggle2);
      made2.dataset["card"] = "tunnel";
      if (shownCard.waiting !== null) {
        made2.append(element("p", "rv-secu-waiting", shownCard.waiting));
      }
      if (shownCard.address !== null) {
        const address2 = shownCard.address;
        const line3 = element("div", "rv-secu-addr");
        line3.append(element("span", "", address2), button4("rv-sec-btn2", "Copy", () => void navigator.clipboard?.writeText(address2).catch(() => void 0)));
        made2.append(line3);
      }
      if (shownCard.error !== null) {
        made2.append(element("div", "rv-secu-errbox", shownCard.error));
      }
      if (shownCard.warning !== null) {
        made2.append(element("div", "rv-secu-warn", shownCard.warning));
      }
      if (shownCard.panel !== null) {
        made2.append(element("div", "rv-secu-panel", shownCard.panel));
      }
      if (view.tunnelMessage !== null) {
        const message = element("div", "rv-secu-err", view.tunnelMessage);
        message.setAttribute("role", "alert");
        made2.append(message);
      }
      return made2;
    };
    const newKeyForm = () => {
      const form = element("div", "rv-secu-form");
      const label = (text8, input) => {
        const made2 = element("label", "rv-secu-flabel", text8);
        made2.htmlFor = input.id;
        return made2;
      };
      form.append(label("Name (which program it's for)", nameInput), nameInput, label("Power level", scopeSelect), scopeSelect, label("Expires", expirySelect), expirySelect);
      if (view.formMessage !== null) {
        const message = element("div", "rv-secu-err", view.formMessage);
        message.setAttribute("role", "alert");
        form.append(message);
      }
      const buttons = element("div", "rv-secu-btns");
      buttons.append(
        button4("rv-sec-btn", "Create key", () => void createKey(), view.busy),
        button4("rv-sec-btn2", "Cancel", () => {
          view.form = false;
          view.formMessage = null;
          render();
        }, view.busy)
      );
      form.append(buttons);
      return form;
    };
    const onceBox = (made2) => {
      const box = element("div", "rv-secu-once");
      box.append(element("b", "", `Your new key for "${made2.name}"`), element("div", "rv-secu-key", made2.key), element("div", "rv-secu-oncenote", SHOWN_ONCE));
      const buttons = element("div", "rv-secu-btns");
      const copy2 = button4("rv-sec-btn", "Copy", () => {
        void navigator.clipboard?.writeText(made2.key).then(
          () => {
            copy2.textContent = "Copied";
          },
          () => void 0
        );
      });
      buttons.append(
        copy2,
        button4("rv-sec-btn2", "Done", () => {
          forgetKey();
          render();
        })
      );
      box.append(buttons);
      return box;
    };
    const keyTable = (keys) => {
      const table2 = element("table", "rv-secu-keys");
      const head2 = element("tr", "");
      for (const title of ["Name", "Key", "Power", "Created", "Expires", "Last used", ""]) {
        head2.append(element("th", "", title));
      }
      table2.append(head2);
      for (const row3 of keys) {
        const cells = keyCells(row3);
        const line3 = element("tr", "rv-secu-keyrow");
        line3.dataset["key"] = row3.id;
        const scope2 = element("span", "rv-secu-chip rv-secu-scope", cells.scope);
        scope2.title = cells.scopeCode;
        const scopeCell = element("td", "");
        scopeCell.append(scope2);
        const expires = element("td", "rv-secu-expires", cells.expires);
        if (cells.expired) {
          expires.append(" ", element("span", "rv-secu-chip rv-secu-expired", "Expired"));
        }
        const act = element("td", "");
        act.append(
          button4("rv-sec-danger", "Revoke", () => {
            view.revoking = row3.id;
            render();
          }, view.busy)
        );
        line3.append(element("td", "rv-secu-kname", cells.name), element("td", "rv-sec-mono", cells.hint), scopeCell, element("td", "", cells.created), expires, element("td", "", cells.lastUsed), act);
        table2.append(line3);
        if (view.revoking === row3.id) {
          const ask = element("tr", "rv-secu-askrow");
          const cell2 = element("td", "");
          cell2.colSpan = 7;
          const confirm = element("div", "rv-secu-confirm", revokeQuestion(row3.name));
          confirm.setAttribute("role", "alert");
          const buttons = element("div", "rv-secu-btns");
          buttons.append(
            button4("rv-sec-danger rv-secu-dorevoke", "Revoke", () => void revoke(row3.id), view.busy),
            button4("rv-sec-btn2", "Cancel", () => {
              view.revoking = null;
              render();
            }, view.busy)
          );
          confirm.append(buttons);
          cell2.append(confirm);
          ask.append(cell2);
          table2.append(ask);
        }
      }
      if (keys.length === 0) {
        const line3 = element("tr", "");
        const cell2 = element("td", "rv-secu-none", NO_KEYS);
        cell2.colSpan = 7;
        line3.append(cell2);
        table2.append(line3);
      }
      return table2;
    };
    const keysCard = () => {
      const add = button4(
        "rv-sec-btn2 rv-secu-newkey",
        "＋ New key",
        () => {
          nameInput.value = "";
          scopeSelect.value = "read";
          expirySelect.value = DEFAULT_EXPIRY;
          view.form = true;
          view.formMessage = null;
          render();
          nameInput.focus();
        },
        view.form || shown3 !== null || view.busy
      );
      const made2 = card2("Named keys", KEYS_NOTE, add);
      made2.dataset["card"] = "keys";
      if (view.form) {
        made2.append(newKeyForm());
      }
      if (shown3 !== null) {
        made2.append(onceBox(shown3));
      }
      if (view.keys === null) {
        made2.append(element("p", "rv-secu-none", "Reading the keys…"));
      } else if (view.keys !== void 0) {
        made2.append(keyTable(view.keys));
      }
      return made2;
    };
    function forgetKey() {
      if (shown3 !== null) {
        shown3.key = "";
      }
      shown3 = null;
    }
    function render() {
      if (closed) {
        return;
      }
      const parts2 = [element("h2", "rv-sec-title", "Security"), element("p", "rv-sec-note", NOTE2)];
      const read2 = view.security;
      if (read2 === null) {
        parts2.push(element("p", "rv-sec-note", "Reading the settings…"));
      } else {
        parts2.push(originsCard(read2), tunnelCard(read2));
      }
      parts2.push(keysCard());
      place2.replaceChildren(...parts2);
    }
    render();
    void reloadSecurity();
    void reloadKeys();
    let dirty = null;
    const cleanup = makeCleanup();
    cleanup.watch(changes, (now) => {
      if (now.known && dirty !== null && dirty !== now.dirty) {
        void reloadSecurity(true);
      }
      if (now.known) {
        dirty = now.dirty;
      }
    });
    return () => {
      closed = true;
      cleanup.run();
      forgetKey();
      originInput.value = "";
      nameInput.value = "";
      place2.replaceChildren();
    };
  }

  // src/parts/security/register.ts
  registerPart({
    slot: "settings",
    key: "security",
    label: "Security",
    order: 50,
    modes: ["browser", "panel"],
    mount: draw6
  });

  // src/parts/system/caches-card.ts
  function button5(className, words, focus, act, disabled = false) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.disabled = disabled;
    made2.dataset["focus"] = focus;
    made2.addEventListener("click", act);
    return made2;
  }
  function contentsList(contents) {
    const list2 = element("ul", "rv-cache-entries");
    for (const item2 of contents.items) {
      const line3 = element("li", "rv-cache-entry");
      const name = element("span", "rv-cache-entry-name", item2.name);
      name.title = item2.path;
      line3.append(name, element("span", "rv-cache-entry-size", item2.size));
      list2.append(line3);
    }
    for (const words of contents.lines) {
      list2.append(element("li", "rv-cache-entries-note", words));
    }
    return list2;
  }
  function rowLines(row3, busy, act) {
    const line3 = element("tr", "rv-cache-row");
    line3.dataset["key"] = row3.key;
    const tick = element("td", "rv-cache-tick");
    if (row3.tickable) {
      const box = element("input", "rv-cache-box");
      box.type = "checkbox";
      box.checked = row3.ticked;
      box.disabled = busy || row3.measuring !== null;
      box.dataset["focus"] = `tick:${row3.key}`;
      box.setAttribute("aria-label", `Clear ${row3.name}`);
      if (row3.measuring !== null) {
        box.title = row3.measuring;
      } else if (row3.warning !== null) {
        box.title = "Only by hand: tick it yourself";
      }
      box.addEventListener("change", () => act({ does: "tick", key: row3.key, on: box.checked }));
      tick.append(box);
    }
    const name = element("td", "rv-cache-name");
    name.append(element("span", "rv-cache-label", row3.name));
    for (const path of row3.paths) {
      name.append(element("small", "rv-cache-path", path));
    }
    name.append(element("small", "rv-cache-count", row3.count));
    if (row3.reason !== null) {
      name.append(element("small", "rv-cache-reason", row3.reason));
    }
    if (row3.warning !== null) {
      name.append(element("small", "rv-cache-warning", row3.warning));
    }
    const size3 = element("td", "rv-cache-r");
    size3.append(element("span", "rv-cache-size", row3.size));
    if (row3.contentsButton !== null) {
      size3.append(" ", button5("rv-cache-contents rv-caches-btn2 rv-caches-small", row3.contentsButton, `contents:${row3.key}`, () => act({ does: "contents", key: row3.key })));
    }
    line3.append(tick, name, size3);
    if (row3.contents === null) {
      return [line3];
    }
    const more = element("tr", "rv-cache-contents-row");
    more.dataset["key"] = row3.key;
    const cell2 = element("td", "rv-cache-contents-cell");
    cell2.colSpan = 3;
    cell2.append(contentsList(row3.contents));
    more.append(cell2);
    return [line3, more];
  }
  function question2(asked2, act) {
    const box = element("div", "rv-caches-question");
    box.setAttribute("role", "alertdialog");
    const said = element("div", "rv-caches-question-text", asked2.text);
    const list2 = element("ul", "rv-caches-question-list");
    for (const item2 of asked2.items) {
      list2.append(element("li", "rv-caches-question-item", item2));
    }
    said.append(list2);
    if (asked2.note !== null) {
      said.append(element("div", "rv-caches-question-note", asked2.note));
    }
    const actions = element("div", "rv-caches-question-actions");
    actions.append(
      button5("rv-caches-yes rv-caches-danger", "Delete", "yes", () => act({ does: "yes" })),
      button5("rv-caches-no rv-caches-btn2", "Cancel", "no", () => act({ does: "no" }))
    );
    box.append(said, actions);
    return box;
  }
  function cachesCard(view, act) {
    const card3 = element("section", "rv-caches-card");
    const title = element("h3", "rv-caches-title");
    title.append(element("span", "rv-caches-heading", "Caches"));
    if (view.free !== null) {
      title.append(element("span", "rv-caches-pill rv-caches-free", view.free));
    }
    title.append(button5("rv-caches-refresh rv-caches-btn2", view.refreshButton, "refresh", () => act({ does: "refresh" }), view.busy));
    card3.append(title);
    for (const words of [view.status, view.refreshing]) {
      if (words !== null) {
        card3.append(element("div", "rv-caches-status", words));
      }
    }
    if (view.rows.length > 0) {
      const table2 = element("table", "rv-caches-table");
      for (const row3 of view.rows) {
        table2.append(...rowLines(row3, view.busy, act));
      }
      if (view.total !== null) {
        const total = element("tr", "rv-cache-total-row");
        const label = element("td", "rv-cache-name");
        label.append(element("b", "", "Total"));
        const size3 = element("td", "rv-cache-r");
        size3.append(element("b", "rv-caches-total", view.total));
        total.append(element("td", ""), label, size3);
        table2.append(total);
      }
      card3.append(table2);
    }
    const actions = element("div", "rv-caches-actions");
    actions.append(button5("rv-caches-clear rv-caches-danger", "Clear", "clear", () => act({ does: "clear" }), !view.canClear));
    card3.append(actions);
    if (view.question !== null) {
      card3.append(question2(view.question, act));
    }
    if (view.outcome !== null) {
      const shown3 = element("div", `rv-caches-outcome ${view.outcome.kind === "ok" ? "rv-caches-done" : "rv-caches-warn"}`);
      shown3.setAttribute("role", "status");
      shown3.append(...view.outcome.lines.map((line3) => element("div", "rv-caches-outcome-line", line3)));
      card3.append(shown3);
    }
    return card3;
  }

  // src/parts/system/caches-read.ts
  function fields2(value) {
    return value !== null && typeof value === "object" && !Array.isArray(value) ? value : void 0;
  }
  function text3(value) {
    return typeof value === "string" ? value : null;
  }
  function count2(value) {
    return typeof value === "number" && Number.isInteger(value) && value >= 0 ? value : null;
  }
  function texts2(value) {
    return Array.isArray(value) ? value.filter((one) => typeof one === "string") : [];
  }
  function readRow5(value) {
    const row3 = fields2(value);
    const key = text3(row3?.key);
    if (row3 === void 0 || key === null || key === "") {
      return void 0;
    }
    return {
      key,
      group: text3(row3.group) ?? "",
      paths: texts2(row3.paths),
      measuredPaths: texts2(row3.measured_paths),
      size: count2(row3.size_bytes) ?? 0,
      entries: count2(row3.entry_count) ?? 0,
      present: row3.present === true,
      clearable: row3.clearable === true,
      clearSize: count2(row3.clear_size_bytes) ?? 0,
      blocked: text3(row3.blocked_reason)
    };
  }
  function readCaches(value) {
    const answer = fields2(value);
    if (answer === void 0) {
      return void 0;
    }
    const rows3 = Array.isArray(answer.caches) ? answer.caches : [];
    return {
      rows: rows3.map(readRow5).filter((row3) => row3 !== void 0),
      total: count2(answer.total_bytes),
      free: count2(answer.free_bytes),
      refreshing: answer.refreshing === true
    };
  }
  function readEntry(value) {
    const entry = fields2(value);
    const name = text3(entry?.name);
    if (entry === void 0 || name === null) {
      return void 0;
    }
    return { name, path: text3(entry.path) ?? "", size: count2(entry.size_bytes) ?? 0 };
  }
  function readEntries(value) {
    const answer = fields2(value);
    if (answer === void 0) {
      return void 0;
    }
    const entries2 = Array.isArray(answer.entries) ? answer.entries : [];
    return { entries: entries2.map(readEntry).filter((entry) => entry !== void 0), truncated: answer.truncated === true };
  }
  function readResult(value) {
    const result = fields2(value);
    const key = text3(result?.key);
    if (result === void 0 || key === null) {
      return void 0;
    }
    return { key, freed: count2(result.freed_bytes) ?? 0, errors: texts2(result.errors) };
  }
  function readCleared(value) {
    const answer = fields2(value);
    if (answer === void 0) {
      return void 0;
    }
    const results = Array.isArray(answer.results) ? answer.results : [];
    return {
      results: results.map(readResult).filter((result) => result !== void 0),
      freed: count2(answer.freed_bytes) ?? 0,
      sizes: readCaches(answer.sizes)
    };
  }

  // src/parts/system/caches-words.ts
  var HF_KEYS = ["hf_xet", "hf_assets", "hf_datasets", "hf_hub"];
  var MODELS_KEY = "gateway_models";
  var NAMES2 = {
    gateway_models: "Models folder (Gateway downloads)",
    gateway_runtime: "Runtime files (Gateway)",
    gateway_llama_cpp: "llama.cpp install (Gateway)",
    gateway_logs: "Logs (Gateway)",
    hf_hub: "Hugging Face cache",
    hf_xet: "Hugging Face Xet files",
    hf_assets: "Hugging Face assets",
    hf_datasets: "Hugging Face datasets",
    uv: "uv (Python packages)",
    pip: "pip (Python packages)",
    npm: "npm (JavaScript packages)",
    bun: "Bun (JavaScript packages)",
    torch_inductor: "PyTorch Inductor (compiled kernels)",
    torch_extensions: "PyTorch extensions (compiled)",
    triton: "Triton (compiled kernels)",
    cuda: "CUDA compute cache",
    numba: "Numba (compiled code)",
    matplotlib: "Matplotlib (font lists)",
    vllm: "vLLM"
  };
  function cacheName(key) {
    return NAMES2[key] ?? key;
  }
  function sizeText2(bytes) {
    if (bytes >= 9995e5) {
      return `${(bytes / 1e9).toFixed(1)} GB`;
    }
    if (bytes >= 999500) {
      return `${Math.round(bytes / 1e6)} MB`;
    }
    return `${Math.round(bytes / 1e3)} KB`;
  }
  function freeText(bytes) {
    return `Free space: ${sizeText2(bytes)}`;
  }
  function entriesText(count6) {
    return count6 === 1 ? "1 entry" : `${count6} entries`;
  }
  var MODELS_WARNING = "Never ticked for you. Clearing it deletes every model in it, files you put there by hand included.";
  var QUESTION2 = "Delete these? This cannot be undone.";
  var MODELS_NOTE = "Models named by their own path in the settings are kept.";
  function questionLine(key, bytes) {
    const line3 = `${cacheName(key)} (${sizeText2(bytes)})`;
    return key === MODELS_KEY ? `${line3}, files you put there by hand included` : line3;
  }
  function freedText(bytes, caches, errors) {
    const freed = `Freed ${sizeText2(bytes)} from ${caches} cache${caches === 1 ? "" : "s"}.`;
    return errors === 0 ? `${freed} No errors.` : freed;
  }
  var CLEAR_UNKNOWN = "Clear's result is not known: it may still be running. The sizes were asked again.";
  var LOADING = "Measuring the caches…";
  var FAILED = "The cache sizes could not be read.";
  var NO_ROWS = "No caches were found on this computer.";
  var REFRESHING = "Some caches are still being measured; Refresh shows their newest sizes.";
  var CONTENTS_LOADING = "Reading its contents…";
  var CONTENTS_FAILED = "Its contents could not be read.";
  var CONTENTS_EMPTY = "Nothing in it.";
  var CONTENTS_TRUNCATED = "Measuring ran out of time, so this list or some sizes are short.";

  // src/parts/system/caches-controller.ts
  var GROUPS = ["gateway", "models"];
  function rank(row3) {
    const at3 = GROUPS.indexOf(row3.group);
    return at3 === -1 ? GROUPS.length : at3;
  }
  function tickable(row3) {
    return row3.clearable && row3.blocked === null;
  }
  function openCaches(deps, show2) {
    let open = true;
    let caches;
    let loading = false;
    let clearing = false;
    let asking = false;
    let outcome2 = null;
    const ticked2 = /* @__PURE__ */ new Set();
    const opened3 = /* @__PURE__ */ new Set();
    const contents = /* @__PURE__ */ new Map();
    let round = 0;
    const rows3 = () => (caches?.rows ?? []).filter((row3) => row3.present).sort((a, b) => rank(a) - rank(b));
    const measuring = () => caches?.refreshing === true;
    const canTick = (row3) => tickable(row3) && !measuring();
    const chosen = () => rows3().filter((row3) => canTick(row3) && ticked2.has(row3.key));
    const busy = () => loading || clearing;
    function render() {
      if (open) {
        show2(view());
      }
    }
    function status2() {
      if (caches === void 0) {
        return loading ? LOADING : FAILED;
      }
      return rows3().length === 0 ? NO_ROWS : null;
    }
    function contentsView(key) {
      const now = contents.get(key);
      if (!opened3.has(key) || now === void 0) {
        return null;
      }
      if (now === "loading" || now === "failed") {
        return { items: [], lines: [now === "loading" ? CONTENTS_LOADING : CONTENTS_FAILED] };
      }
      const lines2 = [...now.entries.length === 0 ? [CONTENTS_EMPTY] : [], ...now.truncated ? [CONTENTS_TRUNCATED] : []];
      return { items: now.entries.map((entry) => ({ name: entry.name, path: entry.path, size: sizeText2(entry.size) })), lines: lines2 };
    }
    function rowView(row3) {
      const boxed = tickable(row3);
      const hf = HF_KEYS.includes(row3.key);
      return {
        key: row3.key,
        name: cacheName(row3.key),
        size: sizeText2(row3.size),
        paths: row3.measuredPaths.length > 0 ? row3.measuredPaths : row3.paths,
        count: entriesText(row3.entries),
        tickable: boxed,
        measuring: boxed && measuring() ? REFRESHING : null,
        ticked: canTick(row3) && ticked2.has(row3.key),
        warning: boxed && row3.key === MODELS_KEY ? MODELS_WARNING : null,
        reason: row3.blocked,
        contentsButton: hf ? opened3.has(row3.key) ? "Hide" : "Contents" : null,
        contents: hf ? contentsView(row3.key) : null
      };
    }
    function view() {
      const going = chosen();
      return {
        known: caches !== void 0,
        busy: busy(),
        refreshButton: loading ? "Measuring…" : "Refresh",
        free: caches?.free === null || caches === void 0 ? null : freeText(caches.free),
        status: status2(),
        refreshing: caches?.refreshing === true ? REFRESHING : null,
        rows: rows3().map(rowView),
        total: caches?.total === null || caches === void 0 ? null : sizeText2(caches.total),
        canClear: going.length > 0 && !busy(),
        question: asking ? {
          text: QUESTION2,
          items: going.map((row3) => questionLine(row3.key, row3.clearSize)),
          note: going.some((row3) => row3.key === MODELS_KEY) ? MODELS_NOTE : null
        } : null,
        outcome: outcome2
      };
    }
    function use(now) {
      caches = now;
      if (measuring()) {
        asking = false;
      }
      const shown3 = new Set(rows3().filter(canTick).map((row3) => row3.key));
      for (const key of [...ticked2]) {
        if (!shown3.has(key)) {
          ticked2.delete(key);
        }
      }
    }
    function newRound() {
      round += 1;
      opened3.clear();
      contents.clear();
    }
    async function ask(refresh) {
      loading = true;
      render();
      const now = readCaches(await deps.list(refresh));
      loading = false;
      if (!open) {
        return;
      }
      if (now !== void 0) {
        use(now);
      }
      render();
    }
    async function askContents(key) {
      const mine = round;
      contents.set(key, "loading");
      render();
      const now = readEntries(await deps.entries(key));
      if (!open || mine !== round) {
        return;
      }
      contents.set(key, now ?? "failed");
      render();
    }
    async function clear() {
      const keys = chosen().map((row3) => row3.key);
      clearing = true;
      asking = false;
      outcome2 = null;
      render();
      const reply = await deps.clear(JSON.stringify({ keys }));
      clearing = false;
      if (!open) {
        return;
      }
      const answer = typeof reply === "string" ? void 0 : readCleared(reply.value);
      ticked2.clear();
      newRound();
      if (answer === void 0) {
        outcome2 = reply === "refused" ? null : { kind: "warn", lines: [CLEAR_UNKNOWN] };
        void ask(false);
        return;
      }
      const errors = answer.results.flatMap((result) => result.errors.map((error) => `${cacheName(result.key)}: ${error}`));
      outcome2 = { kind: errors.length === 0 ? "ok" : "warn", lines: [freedText(answer.freed, answer.results.length, errors.length), ...errors] };
      if (answer.sizes === void 0) {
        void ask(false);
        return;
      }
      use(answer.sizes);
      render();
    }
    function toggleContents(key) {
      if (!HF_KEYS.includes(key) || !rows3().some((row3) => row3.key === key)) {
        return;
      }
      if (opened3.has(key)) {
        opened3.delete(key);
        render();
        return;
      }
      opened3.add(key);
      const now = contents.get(key);
      if (now === void 0 || now === "failed") {
        void askContents(key);
        return;
      }
      render();
    }
    void ask(false);
    return {
      press(press) {
        if (!open) {
          return;
        }
        switch (press.does) {
          case "refresh":
            if (!busy()) {
              outcome2 = null;
              asking = false;
              newRound();
              void ask(true);
            }
            break;
          case "tick":
            if (!busy() && rows3().some((row3) => row3.key === press.key && canTick(row3))) {
              if (press.on) {
                ticked2.add(press.key);
              } else {
                ticked2.delete(press.key);
              }
              asking = false;
              render();
            }
            break;
          case "contents":
            toggleContents(press.key);
            break;
          case "clear":
            if (chosen().length > 0 && !busy()) {
              asking = true;
              render();
            }
            break;
          case "yes":
            if (asking && !busy() && chosen().length > 0) {
              void clear();
            }
            break;
          default:
            asking = false;
            render();
        }
      },
      stop() {
        open = false;
      }
    };
  }

  // src/parts/system/draw.ts
  var PAGE3 = {
    list: (refresh) => call("GET", refresh ? "/admin/caches?refresh=1" : "/admin/caches"),
    entries: (key) => call("GET", `/admin/caches/${encodeURIComponent(key)}`),
    async clear(body) {
      const answer = await send("POST", "/admin/caches/clear", body);
      const value = jsonOf(answer);
      if (value !== void 0) {
        return { ok: true, value };
      }
      report(answer);
      const refused = answer !== void 0 && answer.status >= 400 && answer.status < 500 && envelopeMessage(parsed(answer.body)) !== void 0;
      return refused ? "refused" : "unknown";
    }
  };
  function focused2(place2) {
    const now = document.activeElement;
    return now instanceof HTMLElement && place2.contains(now) ? now.dataset["focus"] : void 0;
  }
  function draw7(host) {
    const place2 = element("div", "rv-caches-place");
    host.append(place2);
    let wanted;
    const show2 = (card3) => {
      const now = document.activeElement;
      if (now !== null && now !== document.body && !place2.contains(now)) {
        wanted = void 0;
      } else {
        wanted = focused2(place2) ?? wanted;
      }
      place2.replaceChildren(card3);
      const again = wanted === void 0 ? null : place2.querySelector(`[data-focus="${CSS.escape(wanted)}"]`);
      if (again !== null && !again.disabled) {
        again.focus();
      }
    };
    const caches = openCaches(PAGE3, (view) => show2(cachesCard(view, (press) => caches.press(press))));
    return () => caches.stop();
  }

  // src/parts/system/register.ts
  registerPart({
    slot: "settings",
    key: "system",
    label: "System",
    order: 10,
    modes: ["browser", "panel"],
    mount: draw7
  });

  // src/parts/vram/register.ts
  function vram(system) {
    const cards2 = field(system, "gpus");
    if (!Array.isArray(cards2)) {
      return void 0;
    }
    if (cards2.length === 0) {
      return "—";
    }
    const total = amount(field(cards2[0], "total_bytes"));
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

  // src/services/try-it.ts
  var NO_TRY = {
    stops: "No Try it here: this stops the Gateway, and this page with it.",
    key: "No Try it here: what this route takes is a key, and keys are never typed on this page.",
    newKey: "No Try it here: its answer holds a new key, and keys are never shown on this page.",
    endless: "No Try it here: this answer is a stream that never ends.",
    file: "No Try it here: this answer is a file, not something to read here.",
    changes: "No Try it here: this page can't tell what it changes.",
    takes: "No Try it here: this page can't tell what this route takes."
  };
  var FIXED = {
    "POST /shutdown": NO_TRY.stops,
    "GET /auth": NO_TRY.key,
    "PUT /admin/secrets/{name}": NO_TRY.key,
    "PUT /admin/hf/token": NO_TRY.key,
    "POST /admin/endpoints/{id}": NO_TRY.key,
    // Its answer is the only place a new named key is shown (S-3.16).
    "POST /admin/api-keys": NO_TRY.newKey,
    "HEAD /admin/hf/relay/{tag}/{path}": NO_TRY.file
  };
  var KEY_HEADERS = ["authorization", "x-api-key", "cookie"];
  var FILE_TYPES = ["*/*", "application/octet-stream", "application/zip"];
  var PLACES = ["path", "query", "header", "cookie"];
  function resolved(shape, schemas) {
    const found = objectOf(shape);
    const reference2 = found?.["$ref"];
    if (typeof reference2 !== "string") {
      return found;
    }
    const name = /^#\/components\/schemas\/(.+)$/.exec(reference2)?.[1];
    return name === void 0 ? void 0 : objectOf(objectOf(schemas)?.[name]);
  }
  function writeOnly(param) {
    return param["writeOnly"] === true || objectOf(param["schema"])?.["writeOnly"] === true;
  }
  function params(op) {
    const list2 = op["parameters"] ?? [];
    if (!Array.isArray(list2)) {
      return void 0;
    }
    const read2 = list2.map((one) => objectOf(one));
    return read2.every((one) => one !== void 0) ? read2 : void 0;
  }
  function takesAKey(op, list2, schemas) {
    if (list2.some((param) => param["required"] === true && writeOnly(param))) {
      return true;
    }
    const content = objectOf(objectOf(op["requestBody"])?.["content"]);
    for (const media of Object.values(content ?? {})) {
      const body = resolved(objectOf(media)?.["schema"], schemas);
      const required = body?.["required"];
      const properties = objectOf(body?.["properties"]);
      if (Array.isArray(required) && properties !== void 0) {
        for (const name of required) {
          if (typeof name === "string" && resolved(properties[name], schemas)?.["writeOnly"] === true) {
            return true;
          }
        }
      }
    }
    return false;
  }
  function answerTypes(responses) {
    const all = [];
    const success = [];
    for (const [status2, answer] of Object.entries(responses)) {
      const types = Object.keys(objectOf(objectOf(answer)?.["content"]) ?? {});
      all.push(...types);
      if (/^2\d\d$/.test(status2)) {
        success.push(...types);
      }
    }
    return { all, success };
  }
  function tryItFor(method, path, op, schemas) {
    const fixed = FIXED[`${method} ${path}`];
    if (fixed !== void 0) {
      return { offered: false, reason: fixed };
    }
    const operation = objectOf(op);
    const responses = objectOf(operation?.["responses"]);
    const list2 = operation === void 0 ? void 0 : params(operation);
    if (operation === void 0 || responses === void 0 || list2 === void 0) {
      return { offered: false, reason: NO_TRY.takes };
    }
    const unreadable2 = list2.some((param) => param["required"] === true && (typeof param["name"] !== "string" || !PLACES.includes(String(param["in"]))));
    if (unreadable2) {
      return { offered: false, reason: NO_TRY.takes };
    }
    if (takesAKey(operation, list2, schemas)) {
      return { offered: false, reason: NO_TRY.key };
    }
    const types = answerTypes(responses);
    if (operation["requestBody"] === void 0 && types.all.includes("text/event-stream")) {
      return { offered: false, reason: NO_TRY.endless };
    }
    if (types.success.some((type) => FILE_TYPES.includes(type))) {
      return { offered: false, reason: NO_TRY.file };
    }
    if (method === "GET" || method === "HEAD") {
      return { offered: true, kind: "reading" };
    }
    const applies = operation["x-applies"];
    if (applies !== "none" && applies !== "staged" && applies !== "at_once") {
      return { offered: false, reason: NO_TRY.changes };
    }
    if (operation["x-destructive"] === true) {
      return { offered: true, kind: "red" };
    }
    return { offered: true, kind: applies === "none" ? "light" : "ask" };
  }
  var START_EMPTY = ["query:revision", "header:If-Match"];
  var START_EMPTY_ON = { get_status: ["query:model"] };
  function isDryRun(box) {
    return box.place === "query" && box.name === "dry_run";
  }
  function writeOnlyNames(shape, schemas, seen, found) {
    const here = resolved(shape, schemas);
    if (here === void 0 || seen.has(here)) {
      return;
    }
    seen.add(here);
    for (const [name, field2] of Object.entries(objectOf(here["properties"]) ?? {})) {
      if (resolved(field2, schemas)?.["writeOnly"] === true) {
        found.add(name);
      }
      writeOnlyNames(field2, schemas, seen, found);
    }
    for (const inner of ["items", "additionalProperties"]) {
      writeOnlyNames(here[inner], schemas, seen, found);
    }
    for (const list2 of ["anyOf", "oneOf", "allOf"]) {
      const many = here[list2];
      for (const one of Array.isArray(many) ? many : []) {
        writeOnlyNames(one, schemas, seen, found);
      }
    }
  }
  function tryBody(op, schemas) {
    const media = objectOf(objectOf(objectOf(objectOf(op)?.["requestBody"])?.["content"])?.["application/json"]);
    if (media === void 0) {
      return null;
    }
    const found = /* @__PURE__ */ new Set();
    writeOnlyNames(media["schema"], schemas, /* @__PURE__ */ new Set(), found);
    const writeOnly2 = [...found];
    const example2 = media["example"];
    const whole = answerTypes(objectOf(objectOf(op)?.["responses"]) ?? {}).all.includes("text/event-stream");
    return { example: example2 === void 0 ? "{}" : JSON.stringify(starred(example2, writeOnly2), null, 2), writeOnly: writeOnly2, whole };
  }
  function firstSentence(text8) {
    if (typeof text8 !== "string") {
      return "";
    }
    const end = text8.indexOf(". ");
    return end === -1 ? text8 : text8.slice(0, end + 1);
  }
  function exampleValue(value) {
    if (typeof value === "string") {
      return value;
    }
    return typeof value === "number" || typeof value === "boolean" ? String(value) : "";
  }
  function tryBoxes(op) {
    const operation = objectOf(op);
    const list2 = operation === void 0 ? void 0 : params(operation);
    const boxes = [];
    const emptied = START_EMPTY_ON[String(operation?.["operationId"])] ?? [];
    for (const param of list2 ?? []) {
      const name = param["name"];
      const place2 = param["in"];
      if (typeof name !== "string" || place2 !== "path" && place2 !== "query" && place2 !== "header") {
        continue;
      }
      const secret = writeOnly(param) || place2 === "header" && KEY_HEADERS.includes(name.toLowerCase());
      boxes.push({
        id: `${place2}:${name}`,
        name,
        place: place2,
        required: place2 === "path" || param["required"] === true,
        help: firstSentence(param["description"]),
        value: secret || START_EMPTY.includes(`${place2}:${name}`) || emptied.includes(`${place2}:${name}`) || place2 === "query" && name === "dry_run" ? "" : exampleValue(param["example"]),
        secret
      });
    }
    return boxes;
  }

  // src/services/api-docs.ts
  var DASH = "—";
  var ERROR_SAMPLE = '{\n  "error": {\n    "message": "…",\n    "type": "invalid_request_error",\n    "code": "…"\n  }\n}';
  var METHODS = ["get", "put", "post", "delete", "options", "head", "patch", "trace"];
  var WHERE2 = {
    path: "in the address",
    query: "after ?",
    header: "header",
    cookie: "cookie"
  };
  var SIGN_IN = {
    key: "The Gateway's key (Authorization: Bearer or x-api-key), or the Settings page's sign-in",
    open: "No key needed",
    "keyless-here": "No key needed from a program on this computer; otherwise the key or sign-in",
    "cookie-only": "Only the Settings page's sign-in, in a browser opened from the tray; the key alone is refused",
    unknown: DASH
  };
  function text4(value) {
    return typeof value === "string" && value !== "" ? value : DASH;
  }
  function exampleText(value, indent) {
    if (value === void 0) {
      return null;
    }
    if (typeof value === "string") {
      return value;
    }
    try {
      return JSON.stringify(value, null, indent) ?? null;
    } catch {
      return null;
    }
  }
  function contentExample(content, indent) {
    const first = content === void 0 ? void 0 : Object.values(content)[0];
    return exampleText(objectOf(first)?.["example"], indent);
  }
  function signInWords(kind2) {
    return SIGN_IN[kind2];
  }
  function signIn(security2) {
    if (!Array.isArray(security2)) {
      return "unknown";
    }
    if (security2.length === 0) {
      return "open";
    }
    const cookieOnly = security2.every((one) => {
      const entry = objectOf(one);
      return entry !== void 0 && Object.keys(entry).length === 1 && "cookie" in entry;
    });
    if (cookieOnly) {
      return "cookie-only";
    }
    const optional = security2.some((one) => {
      const entry = objectOf(one);
      return entry !== void 0 && Object.keys(entry).length === 0;
    });
    return optional ? "keyless-here" : "key";
  }
  function marks(op, kind2) {
    const found = [];
    const applies = op["x-applies"];
    if (applies === "staged") {
      found.push({ words: "Waits for Apply", code: "x-applies: staged. The change waits in the orange bar until you press Apply.", kind: "staged" });
    } else if (applies === "at_once") {
      found.push({ words: "Changes at once", code: "x-applies: at_once. It changes something straight away.", kind: "once" });
    }
    if (op["x-restart"] === true) {
      found.push({ words: "May need a restart", code: "x-restart: true. A change it makes can need a restart.", kind: "restart" });
    }
    if (op["x-destructive"] === true) {
      found.push({
        words: "Deletes or stops something",
        code: "x-destructive: true. It deletes files or data, throws away waiting changes, cancels work or stops the Gateway.",
        kind: "danger"
      });
    }
    if (op["x-this-computer-only"] === true) {
      found.push({ words: "This computer only", code: "x-this-computer-only: true. Refused from another computer.", kind: "plain" });
    }
    if (kind2 === "open") {
      found.push({ words: "No key needed", code: "No key or sign-in needed (S-3.2).", kind: "open" });
    }
    return found;
  }
  function readParam(value) {
    const param = objectOf(value);
    if (param === void 0) {
      return void 0;
    }
    const where = param["in"];
    return {
      name: text4(param["name"]),
      where: typeof where === "string" ? WHERE2[where] ?? DASH : DASH,
      required: param["required"] === true,
      description: text4(param["description"]),
      example: exampleText(param["example"], 0) ?? DASH
    };
  }
  function readAnswers(responses) {
    const all = objectOf(responses);
    if (all === void 0) {
      return [];
    }
    return Object.entries(all).flatMap(([status2, value]) => {
      const answer = objectOf(value);
      if (answer === void 0) {
        return [];
      }
      const content = objectOf(answer["content"]);
      const example2 = contentExample(content, 2);
      const refusal = status2 === "default";
      return [
        {
          status: status2,
          label: refusal ? "refusal or failure" : status2,
          description: text4(answer["description"]),
          body: example2 ?? (refusal && content !== void 0 ? ERROR_SAMPLE : null),
          noBody: content === void 0
        }
      ];
    });
  }
  function readRoute(method, path, op, schemas) {
    const tags = op["tags"];
    const group = Array.isArray(tags) ? text4(tags[0]) : DASH;
    const kind2 = signIn(op["security"]);
    const parameters2 = Array.isArray(op["parameters"]) ? op["parameters"] : [];
    const upper = method.toUpperCase();
    return {
      key: `${upper} ${path}`,
      method: upper,
      path,
      name: text4(op["operationId"]),
      group,
      description: text4(op["description"]),
      signIn: kind2,
      marks: marks(op, kind2),
      parameters: parameters2.map(readParam).filter((param) => param !== void 0),
      request: contentExample(objectOf(objectOf(op["requestBody"])?.["content"]), 2),
      answers: readAnswers(op["responses"]),
      tryIt: tryItFor(upper, path, op, schemas),
      boxes: tryBoxes(op),
      body: tryBody(op, schemas)
    };
  }
  function openapiVersion(value) {
    const found = typeof value === "string" ? /^(\d+\.\d+)/.exec(value) : null;
    return found?.[1] ?? DASH;
  }
  function readApiDoc(value) {
    const doc = objectOf(value);
    const paths = objectOf(doc?.["paths"]);
    if (doc === void 0 || paths === void 0) {
      return void 0;
    }
    const rows3 = [];
    const schemas = objectOf(doc["components"])?.["schemas"];
    for (const [path, item2] of Object.entries(paths)) {
      const methods = objectOf(item2) ?? {};
      for (const [method, op] of Object.entries(methods)) {
        const operation = objectOf(op);
        if (METHODS.includes(method) && operation !== void 0) {
          rows3.push(readRoute(method, path, operation, schemas));
        }
      }
    }
    const order = [];
    for (const tag of Array.isArray(doc["tags"]) ? doc["tags"] : []) {
      const name = objectOf(tag)?.["name"];
      if (typeof name === "string" && name !== "" && !order.includes(name)) {
        order.push(name);
      }
    }
    for (const row3 of rows3) {
      if (row3.group !== DASH && !order.includes(row3.group)) {
        order.push(row3.group);
      }
    }
    order.push(DASH);
    const groups = order.map((name) => ({ name, routes: rows3.filter((row3) => row3.group === name) })).filter((group) => group.routes.length > 0);
    return { version: text4(objectOf(doc["info"])?.["version"]), openapi: openapiVersion(doc["openapi"]), groups, total: rows3.length };
  }
  function matches(route, filter) {
    const words = filter.toLowerCase().split(/\s+/).filter((word2) => word2 !== "");
    const hay = `${route.method} ${route.path} ${route.name} ${route.group} ${route.description}`.toLowerCase();
    return words.every((word2) => hay.includes(word2));
  }
  function filtered(doc, filter) {
    return doc.groups.map((group) => ({ name: group.name, routes: group.routes.filter((route) => matches(route, filter)) })).filter((group) => group.routes.length > 0);
  }

  // src/services/settings-ref.ts
  var TOP = "Top of the file";
  var APPLIES = {
    next_start: ["Next start", "A change takes effect when the Gateway next starts."],
    next_request: ["Next request", "A change takes effect from the next request."],
    apply: ["Apply", "A change takes effect when you press Apply."],
    next_download: ["Next download", "A change takes effect at the next download."],
    next_load: ["Next load", "A change takes effect the next time a model loads."]
  };
  var PLURAL = {
    text: "text",
    "true / false": "true / false values",
    "whole number": "whole numbers",
    number: "numbers",
    choice: "choices",
    table: "tables"
  };
  function shown2(value) {
    if (typeof value === "string") {
      return value === "" ? '""' : value;
    }
    try {
      return JSON.stringify(value) ?? DASH;
    } catch {
      return DASH;
    }
  }
  function branches(shape) {
    const any = Array.isArray(shape["anyOf"]) ? shape["anyOf"] : Array.isArray(shape["oneOf"]) ? shape["oneOf"] : void 0;
    return any === void 0 ? [shape] : any.map((one) => objectOf(one)).filter((one) => one !== void 0);
  }
  function either(words) {
    const once = [...new Set(words.filter((word2) => word2 !== DASH))];
    return once.length === 0 ? DASH : once.join(" or ");
  }
  function branchKind(shape) {
    if (Array.isArray(shape["enum"])) {
      return "choice";
    }
    const type = shape["type"];
    const types = Array.isArray(type) ? type : [type];
    return either(
      types.map((one) => {
        switch (one) {
          case "string":
            return "text";
          case "boolean":
            return "true / false";
          case "integer":
            return "whole number";
          case "number":
            return "number";
          case "object":
            return "table";
          case "array": {
            const items = objectOf(shape["items"]);
            const inner = items === void 0 ? DASH : kind(items);
            return inner === DASH ? "list" : `list of ${inner.split(" or ").map((word2) => PLURAL[word2] ?? word2).join(" or ")}`;
          }
          default:
            return DASH;
        }
      })
    );
  }
  function kind(shape) {
    return either(branches(shape).map(branchKind));
  }
  function range(shape) {
    const min = typeof shape["minimum"] === "number" ? shape["minimum"] : void 0;
    const max = typeof shape["maximum"] === "number" ? shape["maximum"] : void 0;
    if (min !== void 0 && max !== void 0) {
      return `${min} to ${max}`;
    }
    if (min !== void 0) {
      return `at least ${min}`;
    }
    return max !== void 0 ? `at most ${max}` : null;
  }
  function characters(count6) {
    return `${count6} character${count6 === 1 ? "" : "s"}`;
  }
  function tableWords(shape) {
    const required = Array.isArray(shape["required"]) ? shape["required"] : [];
    return Object.entries(objectOf(shape["properties"]) ?? {}).map(([key, value]) => {
      const one = objectOf(value) ?? {};
      const words = [kind(one)];
      if (required.includes(key)) {
        words.push("required");
      }
      const allowed2 = either(branches(one).map(branchAllowed));
      if (!["any", "any text", "true, false", DASH].includes(allowed2)) {
        words.push(allowed2);
      }
      return `${key} (${words.join(", ")})`;
    }).join(", ");
  }
  function textAllowed(shape) {
    const parts2 = [];
    if (typeof shape["minLength"] === "number") {
      parts2.push(`at least ${characters(shape["minLength"])}`);
    }
    if (typeof shape["maxLength"] === "number") {
      parts2.push(`at most ${characters(shape["maxLength"])}`);
    }
    if (typeof shape["pattern"] === "string") {
      parts2.push(`text matching ${shape["pattern"]}`);
    }
    const not = objectOf(shape["not"])?.["pattern"];
    if (typeof not === "string") {
      parts2.push(`text not matching ${not}`);
    }
    return parts2.length === 0 ? "any text" : parts2.join(", ");
  }
  function branchAllowed(shape) {
    if ("const" in shape) {
      return shown2(shape["const"]);
    }
    if (Array.isArray(shape["enum"])) {
      return shape["enum"].map(shown2).join(", ");
    }
    switch (shape["type"]) {
      case "string":
        return textAllowed(shape);
      case "boolean":
        return "true, false";
      case "integer":
      case "number":
        return range(shape) ?? "any";
      case "array": {
        const parts2 = [];
        if (typeof shape["minItems"] === "number") {
          parts2.push(`at least ${shape["minItems"]} items`);
        }
        if (typeof shape["maxItems"] === "number") {
          parts2.push(`at most ${shape["maxItems"]} items`);
        }
        const items = objectOf(shape["items"]);
        const kinds = items === void 0 ? [] : branches(items);
        if (kinds.some(isTable)) {
          parts2.push(`each ${kinds.map((one) => isTable(one) ? `a table of ${tableWords(one)}` : kind(one)).join(" or ")}`);
        }
        return parts2.length === 0 ? "any" : parts2.join(", ");
      }
      case "object":
        return "any";
      default:
        return DASH;
    }
  }
  function appliesMark(value) {
    const known = typeof value === "string" ? APPLIES[value] : void 0;
    if (known === void 0) {
      return { words: `Takes effect: ${DASH}`, code: "x-applies: not given.", kind: "plain" };
    }
    return { words: `Takes effect: ${known[0]}`, code: `x-applies: ${String(value)}. ${known[1]}`, kind: "plain" };
  }
  function readRow6(key, value, required) {
    const shape = objectOf(value);
    if (shape === void 0) {
      return { key, kind: DASH, description: DASH, required: required.includes(key), defaultValue: null, allowed: DASH, applies: null, marks: [] };
    }
    const secret = shape["writeOnly"] === true;
    const noEffect = shape["x-no-effect"] === true;
    const marks2 = [];
    if (shape["x-changeable"] === false) {
      marks2.push({ words: "Edit gateway.toml by hand", code: "x-changeable: false. Changed only by editing gateway.toml (S-2.11).", kind: "plain" });
    }
    if (secret) {
      marks2.push({ words: "Secret: never shown", code: 'writeOnly: true. A secret: shown as "***" and never sent back (S-2.12).', kind: "danger" });
    }
    if (noEffect) {
      marks2.push({ words: "Kept, no effect", code: "x-no-effect: true. Accepted and kept, with no effect (S-2.32).", kind: "plain" });
    }
    const description = shape["description"];
    return {
      key,
      kind: kind(shape),
      description: typeof description === "string" && description !== "" ? description : DASH,
      required: required.includes(key),
      defaultValue: secret ? "none" : "default" in shape ? shown2(shape["default"]) : null,
      allowed: either(branches(shape).map(branchAllowed)),
      applies: noEffect ? null : appliesMark(shape["x-applies"]),
      marks: marks2
    };
  }
  function isTable(shape) {
    return shape !== void 0 && objectOf(shape["properties"]) !== void 0;
  }
  function readTable(path, name, shape) {
    const properties = objectOf(shape["properties"]) ?? {};
    const required = Array.isArray(shape["required"]) ? shape["required"] : [];
    const rows3 = [];
    const inner = [];
    for (const [key, value] of Object.entries(properties)) {
      const table2 = objectOf(value);
      if (isTable(table2)) {
        inner.push(...readTable(`${path}.${key}`, `[${path}.${key}]`, table2));
      } else {
        rows3.push(readRow6(key, value, required));
      }
    }
    return [{ name, rows: rows3 }, ...inner];
  }
  function readSettings(value) {
    const properties = objectOf(objectOf(value)?.["properties"]);
    if (properties === void 0) {
      return void 0;
    }
    const required = objectOf(value)?.["required"];
    const top = [];
    const groups = [];
    for (const [key, one] of Object.entries(properties)) {
      const shape = objectOf(one);
      const items = shape?.["type"] === "array" ? objectOf(shape["items"]) : void 0;
      if (isTable(shape)) {
        groups.push(...readTable(key, `[${key}]`, shape));
      } else if (isTable(items)) {
        groups.push(...readTable(key, `[[${key}]]`, items));
      } else {
        top.push(readRow6(key, one, Array.isArray(required) ? required : []));
      }
    }
    const sections = [{ name: TOP, rows: top }, ...groups].filter((section) => section.rows.length > 0);
    return { sections, total: sections.reduce((sum, section) => sum + section.rows.length, 0) };
  }
  function settingLine(row3) {
    const parts2 = [];
    if (row3.required) {
      parts2.push("Required");
    }
    if (row3.defaultValue !== null) {
      parts2.push(`Default: ${row3.defaultValue}`);
    }
    parts2.push(`Allowed: ${row3.allowed}`);
    return parts2.join(" · ");
  }
  function settingMatches(section, row3, filter) {
    const words = filter.toLowerCase().split(/\s+/).filter((word2) => word2 !== "");
    const hay = `${section} ${row3.key} ${row3.description}`.toLowerCase();
    return words.every((word2) => hay.includes(word2));
  }
  function filteredSettings(ref, filter) {
    return ref.sections.map((section) => ({ name: section.name, rows: section.rows.filter((row3) => settingMatches(section.name, row3, filter)) })).filter((section) => section.rows.length > 0);
  }

  // src/services/try-request.ts
  var BODY_ID = "body";
  var SIGNED_OUT_WHY = "You're not signed in to this page any more, so the Gateway refused it. Open Settings again from the tray, then try again. (No key is asked for here.)";
  var STAGED_SCREEN = "Staged: it waits in the orange bar at the top until you press Apply.";
  var STAGED_DOCS = "Staged: it waits for Apply on the Settings page.";
  var DRY_RUN_DONE = "Dry run: nothing was changed. This is what the review would show.";
  var SENT_WHOLE = "Chats are sent whole here: set stream to false.";
  function buildBody(typed, writeOnly2, whole = false) {
    let value;
    try {
      value = JSON.parse(typed);
    } catch (error) {
      const why2 = error instanceof Error ? error.message : String(error);
      return { text: null, error: `This is not valid JSON yet: ${why2}`, keyAt: null, streamed: false };
    }
    const object = objectOf(value);
    if (whole && object !== void 0 && !Object.hasOwn(object, "stream")) {
      value = { ...object, stream: false };
    }
    const streamed = object !== void 0 && Object.hasOwn(object, "stream") && object["stream"] !== false;
    return { text: JSON.stringify(value, null, 2), error: null, keyAt: typedKeyAt(value, writeOnly2), streamed };
  }
  function notSentKey(where) {
    return `Not sent: ${where} looks like a key. Keys are never typed here: leave it as "***" to keep the current key, or change keys elsewhere on this page.`;
  }
  var WORDS = {
    200: ["OK", "Done."],
    202: ["Accepted", "Accepted."],
    400: ["Bad Request", "The request is malformed."],
    401: ["Unauthorized", "Not signed in."],
    404: ["Not Found", "Not found."],
    412: ["Precondition Failed", "The settings changed since you opened this."],
    422: ["Unprocessable Content", "Refused: nothing was changed."],
    428: ["Precondition Required", "The revision is missing."]
  };
  var NAMES3 = {
    201: "Created",
    204: "No Content",
    206: "Partial Content",
    301: "Moved Permanently",
    302: "Found",
    304: "Not Modified",
    403: "Forbidden",
    405: "Method Not Allowed",
    406: "Not Acceptable",
    408: "Request Timeout",
    409: "Conflict",
    410: "Gone",
    413: "Content Too Large",
    415: "Unsupported Media Type",
    429: "Too Many Requests",
    500: "Internal Server Error",
    501: "Not Implemented",
    502: "Bad Gateway",
    503: "Service Unavailable",
    504: "Gateway Timeout"
  };
  var AMBER = [404, 412, 428];
  function addressPart(value) {
    const parts2 = value.split("/");
    if (parts2.some((part2) => part2 === "." || part2 === "..")) {
      return void 0;
    }
    return parts2.map(encodeURIComponent).join("/");
  }
  function buildRequest(path, boxes, values) {
    let address2 = path;
    let ready = true;
    const query = [];
    const headers = {};
    for (const box of boxes) {
      const value = (values[box.id] ?? "").trim();
      if (box.place === "path") {
        const part2 = addressPart(value);
        if (value === "" || part2 === void 0) {
          ready = false;
        }
        address2 = address2.replace(`{${box.name}}`, part2 ?? encodeURIComponent(value));
      } else if (value === "" || box.secret) {
        continue;
      } else if (box.place === "query") {
        query.push(`${encodeURIComponent(box.name)}=${encodeURIComponent(value)}`);
      } else if (!KEY_HEADERS.includes(box.name.toLowerCase())) {
        headers[box.name] = value;
      }
    }
    return { address: query.length === 0 ? address2 : `${address2}?${query.join("&")}`, headers, ready };
  }
  function isJson3(contentType) {
    const type = (contentType ?? "").split(";")[0]?.trim().toLowerCase() ?? "";
    return type === "application/json" || type.endsWith("+json");
  }
  function bodyText(answer) {
    if (answer.body === "") {
      return null;
    }
    const value = isJson3(answer.contentType) ? parsed(answer.body) : void 0;
    return value === void 0 ? answer.body : JSON.stringify(value, null, 2);
  }
  function changeWhy(answer, change2) {
    if (answer.status >= 200 && answer.status < 300) {
      if (change2.dry) {
        return { tone: "good", words: DRY_RUN_DONE };
      }
      return change2.staged ? { tone: "good", words: change2.onDocs ? STAGED_DOCS : STAGED_SCREEN } : null;
    }
    if (answer.status === 412) {
      return {
        tone: "amber",
        words: "Someone (another window, Workshop or a program) changed the settings after this page read them, so nothing was changed.",
        link: { label: "Read again", after: ", check, and send again." }
      };
    }
    if (answer.status === 428) {
      return { tone: "amber", words: "The revision box is empty.", link: { label: "Fill it in", after: " and send again." } };
    }
    if (answer.status === 422) {
      const problems = list(at(at(isJson3(answer.contentType) ? parsed(answer.body) : void 0, "error"), "errors")).filter((problem) => objectOf(problem) !== void 0).map((problem) => ({ pointer: text(at(problem, "pointer"), "") || "(the whole body)", message: text(at(problem, "message"), "") }));
      if (problems.length > 0) {
        return { tone: "err", words: "The Gateway refused the change and staged nothing. What to fix:", items: problems };
      }
    }
    return null;
  }
  function why(answer) {
    if (answer.status === 401) {
      return { tone: "err", words: SIGNED_OUT_WHY };
    }
    if (answer.status < 400) {
      return null;
    }
    const message = envelopeMessage(isJson3(answer.contentType) ? parsed(answer.body) : void 0);
    const tone = answer.status === 404 ? "amber" : "err";
    if (message !== void 0) {
      return { tone, words: message };
    }
    return answer.status === 403 ? { tone, words: THIS_COMPUTER_ONLY } : null;
  }
  function shownAnswer(answer, change2) {
    const ms = `${Math.round(answer.ms)} ms`;
    if (answer.redirect === true) {
      return { status: "Redirect", tone: "warn", plain: "A redirect to another address: not followed here.", ms, facts: [], body: null, why: null };
    }
    if (answer.status === 0) {
      return { status: "No answer", tone: "err", plain: UNREACHABLE, ms, facts: [], body: null, why: null };
    }
    const words = WORDS[answer.status];
    const name = words?.[0] ?? NAMES3[answer.status];
    const facts = [
      ["Content-Type", answer.contentType ?? "—"],
      ["Bytes received", String(answer.bytes)]
    ];
    if (answer.etag !== null) {
      facts.push(["ETag", answer.etag]);
    }
    let tone = "err";
    if (answer.status < 300) {
      tone = "ok";
    } else if (answer.status < 400 || AMBER.includes(answer.status)) {
      tone = "warn";
    }
    return {
      status: name === void 0 ? String(answer.status) : `${answer.status} ${name}`,
      tone,
      plain: words?.[1] ?? "",
      ms,
      facts,
      body: bodyText(answer),
      why: (change2 === void 0 ? null : changeWhy(answer, change2)) ?? why(answer)
    };
  }

  // src/services/try-words.ts
  function requestText(method, sent, signIn2) {
    const lines2 = [`${method} ${sent.address}`];
    for (const [name, value] of Object.entries(sent.headers)) {
      lines2.push(`${name}: ${value}`);
    }
    if (sent.body !== null) {
      lines2.push("Content-Type: application/json");
    }
    if (signIn2 !== "open") {
      lines2.push("Cookie: (this page's sign-in, not shown)");
    }
    return sent.body === null ? lines2.join("\n") : `${lines2.join("\n")}

${sent.body}`;
  }
  function firstSentence2(text8) {
    const end = text8.indexOf(". ");
    return end === -1 ? text8 : text8.slice(0, end + 1);
  }
  function bodyFields(body) {
    try {
      const value = JSON.parse(body ?? "null");
      return value !== null && typeof value === "object" && !Array.isArray(value) ? Object.entries(value) : [];
    } catch {
      return [];
    }
  }
  function item([name, value]) {
    if (value === null) {
      return `${name} goes back to its default`;
    }
    return value === KEEP ? `${name} keeps its current key` : `${name} becomes ${JSON.stringify(value)}`;
  }
  function lightWords(route, sent) {
    switch (route.key) {
      case "POST /v1/chat/completions":
      case "POST /v1/completions":
      case "POST /v1/messages":
      case "POST /v1/responses": {
        const model = bodyFields(sent.body).find(([name]) => name === "model")?.[1];
        const named2 = typeof model === "string" ? model : "named in the body";
        return `This changes no settings, but it runs the model ${named2} to write a reply. For an online model, the provider may charge for it.`;
      }
      case "POST /v1/tools/web_search":
        return "This changes no settings, but it sends your search to Brave Search. Brave may charge for it.";
      case "POST /admin/hf/token/validate":
        return "This changes no settings, but it asks Hugging Face whether it accepts the Gateway's saved token. The token is never shown here.";
      case "POST /admin/library/remove-preview":
        return "This changes no settings and deletes nothing: it only says how much space removing these files would free.";
      case "POST /admin/reveal":
        return "This changes no settings, but it opens a File Explorer window on this computer at the model's files.";
    }
    const own3 = route.description === "—" ? "" : firstSentence2(route.description);
    return own3 === "" ? "This changes no settings." : `This changes no settings. ${own3}`;
  }
  function changeWords(route, sent, values, later) {
    const section = (values["path:section"] ?? "").trim();
    switch (route.key) {
      case "PUT /admin/settings/{section}":
        return `This stages a new [${section}] section of your settings, replacing the whole section: any setting you leave out goes back to its default.${later}`;
      case "PATCH /admin/settings/{section}": {
        const items = bodyFields(sent.body).map(item);
        return `This stages a change to your [${section}] settings: ${items.join("; ") || "nothing listed"}.${later}`;
      }
      case "DELETE /admin/endpoints/{id}":
        return `This stages removing the connection "${(values["path:id"] ?? "").trim()}": its saved key, the online models only it serves, and the aliases that name them.${later}`;
      case "POST /admin/config-apply":
        return "This applies every waiting change now. It cannot be undone from here: changes take effect straight away, a model may be restarted and chats in progress may be cut off.";
      case "POST /admin/load-model": {
        const model = bodyFields(sent.body).find(([name]) => name === "model")?.[1];
        return `This loads ${typeof model === "string" ? model : "the model"} now. Other models may be unloaded to make room, and its files may be downloaded first; it can take minutes.`;
      }
    }
    const staged = route.marks.some((mark2) => mark2.kind === "staged");
    const own3 = route.description === "—" ? "" : firstSentence2(route.description);
    if (staged) {
      return `${own3 || "This stages a change."}${later}`;
    }
    return own3 === "" ? "This changes something straight away." : `${own3} This happens straight away.`;
  }
  function sureOf(route, sent, values, onDocs) {
    const later = onDocs ? " It takes effect only when you press Apply on the Settings page." : " It takes effect only when you press Apply; until then it waits in the orange bar, and you can throw it away there.";
    const red = route.tryIt.offered && route.tryIt.kind === "red";
    const light = route.tryIt.offered && route.tryIt.kind === "light";
    return {
      words: light ? lightWords(route, sent) : changeWords(route, sent, values, later),
      red,
      yes: route.key === "POST /admin/config-apply" ? "Yes, apply now" : "Yes, send it",
      request: requestText(route.method, sent, route.signIn)
    };
  }

  // src/screens/api/try-send.ts
  var TIME_LIMIT_MS = 3e4;
  var CHAT_LIMIT_MS = 3e5;
  var NOT_SENT = "Not sent: this page isn't signed in to the Gateway. Open Settings again from the tray, then try again.";
  function timedOut(limit = TIME_LIMIT_MS) {
    return `No answer within ${limit / 1e3} s: Try it stopped waiting.`;
  }
  function prepared(route, values) {
    const built = buildRequest(route.path, route.boxes, values);
    const body = route.body === null ? null : buildBody(values[BODY_ID] ?? "", route.body.writeOnly, route.body.whole);
    const dry = route.boxes.some((box) => isDryRun(box) && (values[box.id] ?? "").trim() !== "");
    return { built, body, dry, ready: built.ready && (body === null || body.text !== null) };
  }
  function notSentLine(now) {
    const keyAt = now.body?.keyAt ?? null;
    if (keyAt !== null) {
      return notSentKey(keyAt);
    }
    return now.body?.streamed === true ? SENT_WHOLE : null;
  }
  function limitOf(route) {
    return route.body?.whole === true ? CHAT_LIMIT_MS : TIME_LIMIT_MS;
  }
  function sendOne(deps, route, now, place2, settle) {
    const own3 = new AbortController();
    const limit = limitOf(route);
    const kind2 = route.tryIt.offered ? route.tryIt.kind : "reading";
    const staged = route.marks.some((mark2) => mark2.kind === "staged");
    const change2 = kind2 === "reading" || kind2 === "light" ? void 0 : { staged, dry: now.dry, onDocs: place2 === "docs" };
    let open = true;
    let timer;
    const finish2 = (outcome2) => {
      if (open) {
        open = false;
        clearTimeout(timer);
        settle(outcome2);
      }
    };
    timer = setTimeout(() => {
      own3.abort();
      finish2({ answer: null, line: timedOut(limit) });
    }, limit);
    void deps.send(route.method, now.built.address, now.built.headers, own3.signal, now.body?.text ?? null, route.body?.writeOnly ?? []).then((raw) => {
      if (!open) {
        return;
      }
      if (raw !== void 0 && change2 !== void 0 && !change2.dry && raw.status >= 200 && raw.status < 300 && place2 === "screen") {
        deps.changed();
      }
      finish2(raw === void 0 ? { answer: null, line: NOT_SENT } : { answer: shownAnswer(raw, change2), line: null });
    });
    return () => {
      open = false;
      clearTimeout(timer);
      own3.abort();
    };
  }

  // src/screens/api/try-controller.ts
  var COPIED_MS = 1200;
  var REVISION_ID = "query:revision";
  function trySession(deps, redraw, place2 = "screen") {
    let route = null;
    let values = {};
    let stop = null;
    let answer = null;
    let line3 = null;
    let copied = false;
    let confirm = null;
    let asked2 = null;
    let opening = 0;
    let copyTimer;
    const unCopy = () => {
      clearTimeout(copyTimer);
      copied = false;
    };
    const close = () => {
      stop?.();
      stop = null;
      route = null;
      values = {};
      answer = null;
      line3 = null;
      confirm = null;
      asked2 = null;
      opening += 1;
      unCopy();
    };
    const readRevision = (always) => {
      if (route === null || !(REVISION_ID in values)) {
        return;
      }
      const mine = opening;
      const before = values[REVISION_ID];
      void deps.revision().then((revision2) => {
        const stale = opening !== mine || route === null || confirm !== null;
        if (stale || revision2 === void 0 || !always && values[REVISION_ID] !== before) {
          return;
        }
        values[REVISION_ID] = revision2;
        redraw();
      });
    };
    const sendNow = (now) => {
      if (route === null || stop !== null || !now.ready || notSentLine(now) !== null) {
        return;
      }
      answer = null;
      line3 = null;
      unCopy();
      stop = sendOne(deps, route, now, place2, (outcome2) => {
        stop = null;
        answer = outcome2.answer;
        line3 = outcome2.line;
        redraw();
      });
      redraw();
    };
    return {
      view() {
        if (route === null) {
          return null;
        }
        const now = prepared(route, values);
        let pill2 = "signed-out";
        if (route.signIn === "open") {
          pill2 = "open";
        } else if (deps.signedIn()) {
          pill2 = "signed-in";
        }
        return {
          key: route.key,
          kind: route.tryIt.offered ? route.tryIt.kind : "reading",
          pill: pill2,
          boxes: route.boxes,
          values: { ...values },
          address: now.built.address,
          ready: now.ready,
          bodyError: now.body?.error ?? null,
          dry: now.dry,
          sending: stop !== null,
          answer,
          line: line3,
          copied,
          confirm
        };
      },
      open(row3) {
        close();
        if (!row3.tryIt.offered) {
          return;
        }
        route = row3;
        values = Object.fromEntries(row3.boxes.filter((box) => !box.secret).map((box) => [box.id, box.value]));
        if (row3.body !== null) {
          values[BODY_ID] = row3.body.example;
        }
        readRevision(false);
      },
      close,
      type(id, value) {
        if (route !== null && confirm === null && id in values) {
          values[id] = value;
        }
      },
      send() {
        if (route === null || stop !== null || confirm !== null) {
          return;
        }
        const now = prepared(route, values);
        if (!now.ready) {
          return;
        }
        const refused = notSentLine(now);
        if (refused !== null) {
          answer = null;
          line3 = refused;
          redraw();
          return;
        }
        if (!route.tryIt.offered || route.tryIt.kind === "reading" || now.dry) {
          sendNow(now);
          return;
        }
        line3 = null;
        asked2 = now;
        confirm = sureOf(route, { address: now.built.address, headers: now.built.headers, body: now.body?.text ?? null }, values, place2 === "docs");
        redraw();
      },
      yes() {
        const now = asked2;
        if (confirm === null || now === null) {
          return;
        }
        confirm = null;
        asked2 = null;
        sendNow(now);
      },
      cancel() {
        if (confirm !== null) {
          confirm = null;
          asked2 = null;
          redraw();
        }
      },
      reread() {
        if (route === null || confirm !== null) {
          return;
        }
        answer = null;
        redraw();
        readRevision(true);
      },
      resetBody() {
        if (route === null || route.body === null || confirm !== null) {
          return;
        }
        values[BODY_ID] = route.body.example;
        line3 = null;
        redraw();
      },
      copy() {
        if (answer === null || answer.body === null) {
          return;
        }
        deps.copy(answer.body);
        unCopy();
        copied = true;
        redraw();
        copyTimer = setTimeout(() => {
          copied = false;
          redraw();
        }, COPIED_MS);
      }
    };
  }

  // src/screens/api/controller.ts
  var PANEL_LINE = "The API reference opens in a browser: open Settings from the tray.";
  var DOCS_PATH = "/docs";
  function toggle(open, name) {
    if (open.has(name)) {
      open.delete(name);
    } else {
      open.add(name);
    }
  }
  function size(count6) {
    return `${count6} route${count6 === 1 ? "" : "s"}`;
  }
  function openApi(mode2, deps, show2, place2 = "screen") {
    let stopped2 = false;
    if (mode2 === "panel") {
      show2({ kind: "panel", line: PANEL_LINE });
      return { press: () => void 0, stop: () => void 0 };
    }
    let doc;
    let ref;
    let reference2 = "waiting";
    let tab = "routes";
    let filter = "";
    let opened3 = null;
    let status2 = null;
    const open = /* @__PURE__ */ new Set();
    const openSections = /* @__PURE__ */ new Set();
    const draw17 = () => {
      if (stopped2 || doc === void 0) {
        return;
      }
      const words = filter.trim();
      const kept = tab === "routes" ? filtered(doc, words) : [];
      const shownCount = kept.reduce((sum, group) => sum + group.routes.length, 0);
      const sections = tab === "settings" && ref !== void 0 ? filteredSettings(ref, words) : [];
      let empty = null;
      if (tab === "routes" && kept.length === 0) {
        empty = `No route matches "${words}".`;
      } else if (tab === "settings" && ref !== void 0 && sections.length === 0) {
        empty = `No setting matches "${words}".`;
      }
      const groups = kept.map((group) => ({ name: group.name, open: words !== "" || open.has(group.name), size: size(group.routes.length), routes: group.routes }));
      const cards2 = sections.map((section) => ({ ...section, open: words !== "" || openSections.has(section.name) }));
      const opens = tab === "routes" ? groups.map((group) => group.open) : cards2.map((card3) => card3.open);
      show2({
        kind: "shown",
        doc,
        newTab: place2 === "screen" ? DOCS_PATH : null,
        tab,
        filter,
        groups,
        count: tab === "routes" && words !== "" ? `${shownCount} of ${doc.total}` : null,
        empty,
        reference: reference2,
        sections: cards2,
        opened: opened3,
        status: status2,
        trying: trying.view(),
        canExpand: words === "" && opens.includes(false),
        canCollapse: words === "" && opens.includes(true)
      });
    };
    const fold = (on) => {
      const names = tab === "routes" ? (doc?.groups ?? []).map((group) => group.name) : (ref?.sections ?? []).map((section) => section.name);
      const set = tab === "routes" ? open : openSections;
      set.clear();
      if (on) {
        for (const name of names) {
          set.add(name);
        }
      } else if (tab === "routes") {
        opened3 = null;
        status2 = null;
      }
    };
    const trying = trySession(deps.tryIt, () => draw17(), place2);
    const route = (key) => doc?.groups.flatMap((group) => group.routes).find((one) => one.key === key);
    show2({ kind: "waiting" });
    void deps.schema().then((value) => {
      if (stopped2) {
        return;
      }
      ref = readSettings(value);
      reference2 = ref === void 0 ? "failed" : "read";
      const first = ref?.sections[0];
      if (first !== void 0) {
        openSections.add(first.name);
      }
      draw17();
    });
    void deps.describe().then((value) => {
      if (stopped2) {
        return;
      }
      doc = readApiDoc(value);
      if (doc === void 0) {
        show2({ kind: "failed" });
        return;
      }
      const first = doc.groups[0];
      if (first !== void 0) {
        open.add(first.name);
      }
      draw17();
    });
    return {
      press(press) {
        if (doc === void 0) {
          return;
        }
        const before = opened3;
        switch (press.does) {
          case "tab":
            tab = press.tab;
            filter = "";
            opened3 = null;
            status2 = null;
            break;
          case "filter":
            filter = press.text;
            opened3 = null;
            status2 = null;
            break;
          case "group":
            toggle(open, press.name);
            break;
          case "section":
            toggle(openSections, press.name);
            break;
          case "all":
            if (filter.trim() !== "") {
              return;
            }
            fold(press.open);
            break;
          case "route":
            if (opened3 === press.key) {
              opened3 = null;
              status2 = null;
            } else {
              opened3 = press.key;
              status2 = route(press.key)?.answers[0]?.status ?? null;
            }
            break;
          case "answer":
            if (opened3 === press.key) {
              status2 = press.status;
            }
            break;
          case "try": {
            const row3 = opened3 === press.key ? route(press.key) : void 0;
            if (row3 !== void 0) {
              trying.open(row3);
            }
            break;
          }
          case "try-close":
            trying.close();
            break;
          // These draw again themselves when what is shown changes; typing never does.
          case "try-type":
            trying.type(press.id, press.value);
            return;
          case "try-send":
            trying.send();
            return;
          case "try-yes":
            trying.yes();
            return;
          case "try-cancel":
            trying.cancel();
            return;
          case "try-reread":
            trying.reread();
            return;
          case "try-reset-body":
            trying.resetBody();
            return;
          case "try-copy":
            trying.copy();
            return;
        }
        if (opened3 !== before) {
          trying.close();
        }
        draw17();
      },
      stop() {
        stopped2 = true;
        trying.close();
      }
    };
  }

  // src/screens/api/draw-sure.ts
  var CANCEL_DEFAULT = "Cancel is the default: Enter or Esc cancels.";
  function sureDialog(sure, act) {
    const background = element("div", "rv-sure-bg");
    const dialog = element("div", "rv-sure");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    const title = element("h3", "rv-sure-title", "Are you sure?");
    title.id = "rv-sure-title";
    dialog.setAttribute("aria-labelledby", title.id);
    const cancel = element("button", "rv-sure-cancel", "Cancel");
    cancel.type = "button";
    cancel.addEventListener("click", () => act({ does: "try-cancel" }));
    const yes = element("button", sure.red ? "rv-sure-yes rv-sure-red" : "rv-sure-yes", sure.yes);
    yes.type = "button";
    yes.addEventListener("click", () => act({ does: "try-yes" }));
    const buttons = element("div", "rv-sure-btns");
    buttons.append(cancel, yes);
    dialog.append(
      title,
      element("p", sure.red ? "rv-sure-what rv-sure-danger" : "rv-sure-what", sure.words),
      element("div", "rv-sure-lbl", "The exact request"),
      element("pre", "rv-api-json rv-sure-request", sure.request),
      buttons,
      element("div", "rv-sure-small", CANCEL_DEFAULT)
    );
    dialog.addEventListener("keydown", (event) => {
      if (event.key === "Tab") {
        event.preventDefault();
        (event.target === cancel ? yes : cancel).focus();
        return;
      }
      if (event.key === "Escape" || event.key === "Enter" && event.target !== yes) {
        event.preventDefault();
        act({ does: "try-cancel" });
      }
    });
    background.addEventListener("click", (event) => {
      if (event.target === background) {
        act({ does: "try-cancel" });
      }
    });
    background.append(dialog);
    queueMicrotask(() => cancel.focus());
    return background;
  }

  // src/screens/api/draw-try.ts
  var READING_HINT = "Sends a real request to this Gateway; it changes nothing.";
  var CHANGING_HINT = "Sends a real request that changes something; you are asked first.";
  var LIGHT_HINT = "Sends a real request that changes no settings; you are asked first.";
  var PILL = {
    "signed-in": "Sent with this page's sign-in · no key typed or shown",
    open: "No sign-in needed",
    "signed-out": "Not signed in"
  };
  var PLACES2 = [
    ["path", "In the address"],
    ["query", "After ? in the address"],
    ["header", "Headers"]
  ];
  var LEFT_OUT = "Left out: it carries a key, and keys are never typed here.";
  function button6(className, words, act) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.addEventListener("click", act);
    return made2;
  }
  function helpWithLink(words, label, press, after = "") {
    const help = element("div", "rv-try-help", words);
    help.append(button6("rv-try-link", label, press));
    if (after !== "") {
      help.append(after);
    }
    return help;
  }
  function setAddress(line3, method, address2) {
    line3.replaceChildren(element("b", "", method), ` ${address2}`);
  }
  function boxInput(box, value, typed) {
    if (isDryRun(box)) {
      const tick = element("input", "rv-try-tick");
      tick.type = "checkbox";
      tick.checked = value.trim() !== "";
      tick.dataset["id"] = box.id;
      tick.addEventListener("change", () => typed(box, tick.checked ? "true" : ""));
      const label = element("label", "rv-try-chk");
      label.append(tick, " Change nothing (dry run): only check it and show what would change");
      return label;
    }
    const input = element("input", "rv-try-input");
    input.type = "text";
    input.spellcheck = false;
    input.value = value;
    input.dataset["id"] = box.id;
    input.setAttribute("aria-label", box.name);
    input.addEventListener("input", () => typed(box, input.value));
    return input;
  }
  function boxRow(box, value, typed, act) {
    const label = element("div", "rv-try-label", box.name);
    if (box.required) {
      label.append(element("span", "rv-api-required", "required"));
    }
    if (box.secret) {
      label.append(element("small", "", box.place === "header" ? "header" : "after ?"));
      return [label, element("div", "rv-try-help rv-try-left-out", LEFT_OUT)];
    }
    const cell2 = element("div", "rv-try-cell");
    cell2.append(boxInput(box, value, typed));
    if (box.id === "query:revision") {
      cell2.append(helpWithLink("Filled in from this page's last read of the settings. ", "Read again", () => act({ does: "try-reread" })));
    } else if (box.id === "header:If-Match") {
      cell2.append(element("div", "rv-try-help", "Or send the revision here instead; leave it empty."));
    } else if (box.help !== "" && !isDryRun(box)) {
      cell2.append(element("div", "rv-try-help", box.help));
    }
    return [label, cell2];
  }
  function bodyRows(text8, typed, act) {
    const label = element("div", "rv-try-label rv-try-body-label", "body");
    label.append(element("small", "", "filled in from the example"));
    const box = element("textarea", "rv-try-input rv-try-body-box");
    box.spellcheck = false;
    box.value = text8;
    box.rows = Math.min(10, text8.split("\n").length + 1);
    box.dataset["id"] = BODY_ID;
    box.setAttribute("aria-label", "Request body (JSON)");
    box.addEventListener("input", () => typed(box.value));
    const error = element("div", "rv-try-bodyerr");
    const cell2 = element("div", "rv-try-cell");
    cell2.append(box, helpWithLink('A key may only be sent back as "***" (keeps the current one). ', "Back to the example", () => act({ does: "try-reset-body" })), error);
    return { rows: [element("div", "rv-try-sec", "Request body (JSON)"), label, cell2], error };
  }
  function whyBox(why2, act) {
    const box = element("div", `rv-try-why rv-try-${why2.tone}`, why2.words);
    if (why2.link !== void 0) {
      box.append(" ", button6("rv-try-link", why2.link.label, () => act({ does: "try-reread" })), why2.link.after);
    }
    if (why2.items !== void 0) {
      const list2 = element("ul", "rv-try-fix");
      for (const item2 of why2.items) {
        const line3 = element("li", "");
        line3.append(element("code", "", item2.pointer), `: ${item2.message}`);
        list2.append(line3);
      }
      box.append(list2);
    }
    return box;
  }
  function answerBox(answer, copied, act) {
    const box = element("div", "rv-try-answer");
    const head2 = element("div", "rv-try-ans-head");
    head2.append(
      element("span", `rv-try-stat rv-try-${answer.tone}`, answer.status),
      element("span", "rv-try-plain", answer.plain),
      element("span", "rv-try-ms", answer.ms)
    );
    if (answer.body !== null) {
      head2.append(button6("rv-try-btn rv-try-copy", copied ? "Copied" : "Copy", () => act({ does: "try-copy" })));
    }
    box.append(head2);
    if (answer.why !== null) {
      box.append(whyBox(answer.why, act));
    }
    const facts = element("div", "rv-try-facts");
    for (const [label, value] of answer.facts) {
      facts.append(element("span", "", label), element("span", "", value));
    }
    box.append(facts);
    box.append(answer.body === null ? element("div", "rv-api-nobody rv-try-nobody", "No body.") : element("pre", "rv-api-json rv-try-body", answer.body));
    return box;
  }
  function opened(route, trying, act) {
    const box = element("div", "rv-try");
    const head2 = element("div", "rv-try-head");
    head2.append(
      element("span", "rv-try-title", "Try it"),
      element("span", `rv-try-signin rv-try-pill-${trying.pill}`, PILL[trying.pill]),
      button6("rv-try-btn rv-try-close", "Close", () => act({ does: "try-close" }))
    );
    box.append(head2);
    const values = { ...trying.values };
    const send2 = button6("rv-try-send", "Send", () => act({ does: "try-send" }));
    const address2 = element("span", "rv-try-addr");
    let bodyError = null;
    const update = () => {
      const built = buildRequest(route.path, trying.boxes, values);
      const body = route.body === null ? null : buildBody(values[BODY_ID] ?? "", route.body.writeOnly, route.body.whole);
      const dry = trying.boxes.some((one) => isDryRun(one) && (values[one.id] ?? "").trim() !== "");
      setAddress(address2, route.method, built.address);
      send2.disabled = trying.sending || !built.ready || body?.text === null;
      if (trying.kind === "reading") {
        send2.textContent = "Send";
      } else {
        send2.textContent = dry ? "Send (dry run: changes nothing)" : "Send…";
      }
      if (bodyError !== null) {
        bodyError.textContent = body?.error ?? "";
        bodyError.hidden = (body?.error ?? null) === null;
      }
    };
    const typed = (id, value) => {
      values[id] = value;
      act({ does: "try-type", id, value });
      update();
    };
    if (trying.boxes.length === 0 && route.body === null) {
      box.append(element("div", "rv-try-help rv-try-nothing", "This route takes nothing: just Send."));
    } else {
      const grid = element("div", "rv-try-grid");
      for (const [place2, words] of PLACES2) {
        const here = trying.boxes.filter((one) => one.place === place2);
        if (here.length > 0) {
          grid.append(element("div", "rv-try-sec", words));
          for (const one of here) {
            grid.append(...boxRow(one, values[one.id] ?? "", (which, value) => typed(which.id, value), act));
          }
        }
      }
      if (route.body !== null) {
        const made2 = bodyRows(values[BODY_ID] ?? "", (value) => typed(BODY_ID, value), act);
        grid.append(...made2.rows);
        bodyError = made2.error;
      }
      box.append(grid);
    }
    const row3 = element("div", "rv-try-sendrow");
    row3.append(send2, address2);
    box.append(row3);
    update();
    if (trying.sending) {
      box.append(element("div", "rv-try-sending", "Sending…"));
    } else if (trying.answer !== null) {
      box.append(answerBox(trying.answer, trying.copied, act));
    } else if (trying.line !== null) {
      box.append(element("div", "rv-try-line", trying.line));
    }
    if (trying.confirm !== null) {
      box.append(sureDialog(trying.confirm, act));
    }
    return box;
  }
  function tryPart(route, trying, act) {
    const verdict = route.tryIt;
    if (!verdict.offered) {
      return element("div", "rv-try-none", verdict.reason);
    }
    if (trying !== null && trying.key === route.key) {
      return opened(route, trying, act);
    }
    const row3 = element("div", "rv-try-row");
    const open = button6("rv-try-open", "Try it", () => act({ does: "try", key: route.key }));
    let hint = CHANGING_HINT;
    if (verdict.kind === "reading") {
      hint = READING_HINT;
    } else if (verdict.kind === "light") {
      hint = LIGHT_HINT;
    }
    row3.append(open, element("span", "rv-try-hint", hint));
    return row3;
  }

  // src/screens/api/draw-view.ts
  var NOTE3 = "Every route this Gateway answers and every setting it reads, described from its own code, so this always matches what this Gateway does. For people and programs that use the Gateway directly. Open a route and press Try it to send it to this Gateway and see the real answer.";
  var PLACEHOLDER = {
    routes: "Filter by address, name or words",
    settings: "Filter by section, setting or words"
  };
  var EXPAND_ALL = "Expand all";
  var COLLAPSE_ALL = "Collapse all";
  function button7(className, words, act) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.addEventListener("click", act);
    return made2;
  }
  function marksBox(marks2) {
    const box = element("span", "rv-api-marks");
    for (const mark2 of marks2) {
      const one = element("span", `rv-api-mk rv-api-mk-${mark2.kind}`, mark2.words);
      one.title = mark2.code;
      box.append(one);
    }
    return box;
  }
  function signInBox(route) {
    const box = element("span", "rv-api-signin");
    if (route.signIn !== "key") {
      box.textContent = signInWords(route.signIn);
      return box;
    }
    box.append(
      "The Gateway's key (",
      element("code", "", "Authorization: Bearer"),
      " or ",
      element("code", "", "x-api-key"),
      "), or the Settings page's sign-in"
    );
    return box;
  }
  function heading(words) {
    return element("h4", "rv-api-h4", words);
  }
  function example(body) {
    return element("pre", "rv-api-json", body);
  }
  function parameters(route) {
    if (route.parameters.length === 0) {
      return [];
    }
    const table2 = element("table", "rv-api-params");
    const head2 = element("tr", "");
    for (const words of ["Name", "Where", "What it is", "Example"]) {
      head2.append(element("th", "", words));
    }
    table2.append(head2);
    for (const param of route.parameters) {
      const row3 = element("tr", "rv-api-param");
      const name = element("td", "rv-api-param-name", param.name);
      if (param.required) {
        name.append(element("span", "rv-api-required", "required"));
      }
      row3.append(name, element("td", "", param.where), element("td", "", param.description), element("td", "rv-api-param-example", param.example));
      table2.append(row3);
    }
    return [heading("Parameters"), table2];
  }
  function answers2(route, status2, act) {
    if (route.answers.length === 0) {
      return [];
    }
    const tabs = element("div", "rv-api-status-tabs");
    for (const answer of route.answers) {
      const one = button7(
        `rv-api-st${answer.status === status2 ? " rv-on" : ""}`,
        answer.label,
        () => act({ does: "answer", key: route.key, status: answer.status })
      );
      one.dataset["status"] = answer.status;
      one.setAttribute("aria-pressed", String(answer.status === status2));
      tabs.append(one);
    }
    const chosen = route.answers.find((answer) => answer.status === status2) ?? route.answers[0];
    const shown3 = [heading("Answers"), tabs];
    if (chosen !== void 0) {
      shown3.push(element("div", "rv-api-st-desc", chosen.description));
      if (chosen.body !== null) {
        shown3.push(example(chosen.body));
      } else if (chosen.noBody) {
        shown3.push(element("div", "rv-api-nobody", "No body."));
      }
    }
    return shown3;
  }
  function detail(route, status2, trying, act) {
    const box = element("div", "rv-api-detail");
    const facts = element("div", "rv-api-kv");
    facts.append(
      element("span", "rv-api-kv-key", "Name for programs"),
      element("span", "rv-api-name rv-api-kv-name", route.name),
      element("span", "rv-api-kv-key", "Sign in"),
      signInBox(route),
      element("span", "rv-api-kv-key", "Marks"),
      marksBox(route.marks)
    );
    box.append(element("p", "rv-api-desc", route.description), tryPart(route, trying, act), facts, ...parameters(route));
    if (route.request !== null) {
      box.append(heading("Example request body"), example(route.request));
    }
    box.append(...answers2(route, status2, act));
    return box;
  }
  function routeBox(route, view, act) {
    const isOpen = view.opened === route.key;
    const box = element("div", `rv-api-op${isOpen ? " rv-open" : ""}`);
    box.dataset["key"] = route.key;
    const row3 = element("button", "rv-api-op-row");
    row3.type = "button";
    row3.setAttribute("aria-expanded", String(isOpen));
    row3.append(
      element("span", `rv-api-meth rv-api-m-${route.method}`, route.method),
      element("span", "rv-api-path", route.path),
      element("span", "rv-api-name", route.name),
      marksBox(route.marks)
    );
    row3.addEventListener("click", () => act({ does: "route", key: route.key }));
    box.append(row3);
    if (isOpen) {
      box.append(detail(route, view.status, view.trying, act));
    }
    return box;
  }
  function groupBox(group, view, act) {
    const box = element("div", "rv-api-group");
    box.dataset["group"] = group.name;
    const head2 = element("button", "rv-api-g-head");
    head2.type = "button";
    head2.setAttribute("aria-expanded", String(group.open));
    head2.append(element("span", "rv-api-arrow", group.open ? "▾" : "▸"), element("span", "rv-api-g-name", group.name), element("span", "rv-api-n", group.size));
    head2.addEventListener("click", () => act({ does: "group", name: group.name }));
    box.append(head2);
    if (group.open) {
      box.append(...group.routes.map((route) => routeBox(route, view, act)));
    }
    return box;
  }
  function sectionBox(section, act) {
    const box = element("div", "rv-api-group rv-api-section");
    box.dataset["section"] = section.name;
    const head2 = element("button", "rv-api-g-head");
    head2.type = "button";
    head2.setAttribute("aria-expanded", String(section.open));
    const count6 = section.rows.length;
    head2.append(
      element("span", "rv-api-arrow", section.open ? "▾" : "▸"),
      element("span", "rv-api-path rv-api-sec-name", section.name),
      element("span", "rv-api-n", `${count6} setting${count6 === 1 ? "" : "s"}`)
    );
    head2.addEventListener("click", () => act({ does: "section", name: section.name }));
    box.append(head2);
    if (!section.open) {
      return box;
    }
    const table2 = element("table", "rv-api-setref");
    for (const row3 of section.rows) {
      const line3 = element("tr", "rv-api-setting");
      line3.dataset["key"] = row3.key;
      const key = element("td", "rv-api-set-key", row3.key);
      key.append(element("small", "rv-api-set-kind", row3.kind));
      const meaning = element("td", "rv-api-set-desc", row3.description);
      meaning.append(element("small", "rv-api-set-line", settingLine(row3)));
      const applies = element("td", "rv-api-set-applies");
      if (row3.applies !== null) {
        applies.append(marksBox([row3.applies]));
      }
      const marks2 = element("td", "rv-api-set-marks");
      marks2.append(marksBox(row3.marks));
      line3.append(key, meaning, applies, marks2);
      table2.append(line3);
    }
    const wrap = element("div", "rv-api-setref-wrap");
    wrap.append(table2);
    box.append(wrap);
    return box;
  }
  function emptyBox(words) {
    const box = element("div", "rv-api-group");
    box.append(element("div", "rv-api-empty", words));
    return box;
  }
  function magnifier() {
    const ns = "http://www.w3.org/2000/svg";
    const svg2 = document.createElementNS(ns, "svg");
    svg2.setAttribute("viewBox", "0 0 24 24");
    svg2.setAttribute("aria-hidden", "true");
    const circle = document.createElementNS(ns, "circle");
    circle.setAttribute("cx", "11");
    circle.setAttribute("cy", "11");
    circle.setAttribute("r", "6");
    const handle = document.createElementNS(ns, "path");
    handle.setAttribute("d", "M16 16l4 4");
    svg2.append(circle, handle);
    return svg2;
  }
  function newTabLink(address2) {
    const link = element("a", "rv-api-newtab", "Open in a new tab ↗");
    link.href = address2;
    link.target = "_blank";
    link.rel = "noopener";
    return link;
  }
  function typingIn(list2) {
    const active = list2.ownerDocument.activeElement;
    if (active === null || !list2.contains(active) || active.closest(".rv-try") === null) {
      return null;
    }
    const box = active;
    const id = box.dataset["id"];
    if (id === void 0 || box.tagName !== "INPUT" && box.tagName !== "TEXTAREA") {
      return null;
    }
    const text8 = box.type !== "checkbox";
    return {
      id,
      start: text8 ? box.selectionStart : null,
      end: text8 ? box.selectionEnd : null,
      direction: text8 ? box.selectionDirection : null,
      scroll: box.scrollTop
    };
  }
  function keepTyping(list2, typing) {
    const box = Array.from(list2.querySelectorAll(".rv-try [data-id]")).find((one) => one.dataset["id"] === typing.id);
    if (box === void 0) {
      return;
    }
    box.focus({ preventScroll: true });
    if (box.type !== "checkbox" && typing.start !== null && typing.end !== null) {
      const length = box.value.length;
      box.setSelectionRange(Math.min(typing.start, length), Math.min(typing.end, length), typing.direction ?? "none");
    }
    box.scrollTop = typing.scroll;
  }
  function browserView(host, act, newTab) {
    const wrap = element("div", "rv-api");
    const head2 = element("div", "rv-api-head");
    const version = element("span", "rv-api-pill rv-api-version");
    const openapi = element("span", "rv-api-pill rv-api-openapi");
    head2.append(element("span", "rv-api-title", "Runvil Gateway API"), version, openapi);
    if (newTab !== null) {
      head2.append(newTabLink(newTab));
    }
    const routesTab = button7("rv-api-tab", "", () => act({ does: "tab", tab: "routes" }));
    const settingsTab = button7("rv-api-tab", "Settings reference", () => act({ does: "tab", tab: "settings" }));
    const tabs = element("div", "rv-api-tabs");
    tabs.append(routesTab, settingsTab);
    const input = element("input", "rv-api-filter");
    input.type = "text";
    input.setAttribute("aria-label", "Filter");
    input.addEventListener("input", () => act({ does: "filter", text: input.value }));
    const search2 = element("label", "rv-api-search");
    search2.append(magnifier(), input);
    const expand = button7("rv-api-fold-btn", EXPAND_ALL, () => act({ does: "all", open: true }));
    const collapse = button7("rv-api-fold-btn", COLLAPSE_ALL, () => act({ does: "all", open: false }));
    const fold = element("span", "rv-api-fold");
    fold.append(expand, collapse);
    const count6 = element("span", "rv-api-count");
    const tools = element("div", "rv-api-tools");
    tools.append(tabs, search2, fold, count6);
    const list2 = element("div", "rv-api-list");
    wrap.append(head2, element("p", "rv-api-note", NOTE3), tools, list2);
    host.replaceChildren(wrap);
    return (view) => {
      version.textContent = `version ${view.doc.version}`;
      openapi.textContent = `OpenAPI ${view.doc.openapi}`;
      routesTab.textContent = `Routes ${view.doc.total}`;
      for (const [tab, one] of [["routes", routesTab], ["settings", settingsTab]]) {
        one.classList.toggle("rv-on", view.tab === tab);
        one.setAttribute("aria-pressed", String(view.tab === tab));
      }
      input.placeholder = PLACEHOLDER[view.tab];
      if (input.value !== view.filter) {
        input.value = view.filter;
      }
      expand.disabled = !view.canExpand;
      collapse.disabled = !view.canCollapse;
      count6.textContent = view.count ?? "";
      count6.hidden = view.count === null;
      const typing = typingIn(list2);
      if (view.empty !== null) {
        list2.replaceChildren(emptyBox(view.empty));
      } else if (view.tab === "settings") {
        list2.replaceChildren(...view.sections.map((section) => sectionBox(section, act)));
      } else {
        list2.replaceChildren(...view.groups.map((group) => groupBox(group, view, act)));
      }
      if (typing !== null) {
        keepTyping(list2, typing);
      }
    };
  }

  // src/screens/api/draw.ts
  function copy(text8) {
    void navigator.clipboard?.writeText(text8).catch(() => void 0);
  }
  async function revision() {
    return readDirty(await call("GET", DIRTY))?.revision ?? void 0;
  }
  var PAGE4 = {
    describe: () => inBrowserOnly("/openapi.json"),
    schema: () => call("GET", "/admin/schema"),
    tryIt: { send: tryRoute, copy, signedIn: live, revision, changed: () => void changes.refresh() }
  };
  function draw8(host, context) {
    const onDocs = context.onDocs === true;
    const own3 = onDocs ? host : element("div", "rv-api-screen");
    if (!onDocs) {
      host.append(own3);
    }
    let update;
    const screen = openApi(
      context.mode,
      PAGE4,
      (view) => {
        if (view.kind === "panel") {
          own3.replaceChildren(element("div", "rv-api-panel-only", view.line));
        } else if (view.kind === "shown") {
          update ??= browserView(own3, (press) => screen.press(press), view.newTab);
          update(view);
        } else {
          own3.replaceChildren();
          update = void 0;
        }
      },
      onDocs ? "docs" : "screen"
    );
    return () => screen.stop();
  }

  // src/screens/api/register.ts
  registerScreen({
    hash: "#/api",
    title: "API",
    menu: { label: "API", icon: "{}", order: 50 },
    modes: ["browser", "panel"],
    alsoOnDocs: true,
    render: draw8
  });

  // src/services/system.ts
  function readMemory(system) {
    const cards2 = field(system, "gpus");
    let card3;
    if (Array.isArray(cards2)) {
      const first = cards2[0];
      card3 = cards2.length === 0 ? null : {
        free: amount(field(first, "free_bytes")) ?? null,
        total: amount(field(first, "total_bytes")) ?? null
      };
    }
    return { card: card3, ramFree: amount(field(field(system, "ram"), "free_bytes")) };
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
    const made2 = makeStore(
      { card: void 0, ramFree: void 0 },
      () => system.watch((answer) => {
        if (answer !== void 0) {
          made2.set(merged(made2.store.now(), readMemory(answer)));
        }
      })
    );
    return made2.store;
  }
  var memory = memoryStore(systemAnswers);
  function readDiskFree(system) {
    const free = amount(field(field(system, "disk"), "free_gb"));
    return free === void 0 ? void 0 : free * 1e9;
  }
  function diskStore(system) {
    const made2 = makeStore(
      void 0,
      () => system.watch((answer) => {
        const free = answer === void 0 ? void 0 : readDiskFree(answer);
        if (free !== void 0) {
          made2.set(free);
        }
      })
    );
    return made2.store;
  }
  var diskFree = diskStore(systemAnswers);

  // src/screens/discover/label.ts
  var digit = (code) => code !== void 0 && code >= "0" && code <= "9";
  var word = (code) => code !== void 0 && /^[A-Za-z0-9_]$/.test(code);
  function literal(text8, at3, wanted) {
    return text8.slice(at3, at3 + wanted.length).toLowerCase() === wanted ? at3 + wanted.length : void 0;
  }
  function digits(text8, at3) {
    if (at3 === void 0) {
      return void 0;
    }
    let end = at3;
    while (digit(text8[end])) {
      end += 1;
    }
    return end > at3 ? end : void 0;
  }
  function rest(text8, at3) {
    let end = at3;
    while (word(text8[end])) {
      end += 1;
    }
    return end;
  }
  function someRest(text8, at3) {
    if (at3 === void 0) {
      return void 0;
    }
    const end = rest(text8, at3);
    return end > at3 ? end : void 0;
  }
  var starts = (text8, at3) => at3 === 0 || "-_./\\ ".includes(text8[at3 - 1] ?? "");
  var ends = (text8, at3) => at3 === text8.length || "-./\\".includes(text8[at3] ?? "");
  function bpw(text8, at3) {
    let end = digits(text8, literal(text8, at3, "-"));
    if (end === void 0) {
      return void 0;
    }
    const dot = literal(text8, end, ".");
    if (dot !== void 0) {
      end = digits(text8, dot);
    }
    return end === void 0 ? void 0 : literal(text8, end, "bpw");
  }
  function forms(text8, at3) {
    const whole = (end) => end === text8.length ? end : void 0;
    const after = (end, wanted) => end === void 0 ? void 0 : literal(text8, end, wanted);
    const q2 = digits(text8, literal(text8, at3, "q"));
    const mx = literal(text8, at3, "mxfp");
    const nv = literal(text8, at3, "nvfp");
    const found = [
      [whole(mx === void 0 ? void 0 : rest(text8, mx)), false],
      [whole(nv === void 0 ? void 0 : rest(text8, nv)), false],
      [someRest(text8, after(digits(text8, literal(text8, at3, "iq")), "_")), false],
      [digits(text8, after(digits(text8, literal(text8, at3, "tq")), "_")), false],
      [someRest(text8, after(q2, "_k_")), false],
      [digits(text8, after(q2, "_")), false],
      [after(q2, "_k"), false],
      [literal(text8, at3, "bf16"), true],
      [literal(text8, at3, "f16"), true],
      [literal(text8, at3, "f32"), true]
    ];
    return found.filter((one) => one[0] !== void 0);
  }
  function quantAt(text8, at3) {
    const tryFrom = (core2) => {
      for (const [end, float] of forms(text8, core2)) {
        const suffix = bpw(text8, end);
        const last = suffix !== void 0 && ends(text8, suffix) ? suffix : end;
        if (ends(text8, last)) {
          return [last, float];
        }
      }
      return void 0;
    };
    const core = literal(text8, at3, "ud-") ?? at3;
    return tryFrom(core) ?? (core !== at3 ? tryFrom(at3) : void 0);
  }
  function firstQuant(text8) {
    const found = [];
    let at3 = 0;
    while (at3 < text8.length) {
      const quant = starts(text8, at3) ? quantAt(text8, at3) : void 0;
      if (quant === void 0) {
        at3 += 1;
      } else {
        found.push({ text: text8.slice(at3, quant[0]), float: quant[1] });
        at3 = quant[0];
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
    const safe = parts2.every((part2) => part2 !== "" && part2 !== "." && part2 !== ".." && !part2.includes("\\"));
    return safe && name.endsWith(".gguf") && name.length > 5 && !name.includes("mmproj") && !name.startsWith("imatrix") && !isHelper(lower);
  }

  // src/screens/discover/fit.ts
  var GUESS_PER_BILLION = 6e8;
  function guessBytes(name) {
    const found = /(?:^|[^A-Za-z0-9.])(\d+(?:\.\d+)?)B(?![A-Za-z0-9])/i.exec(name);
    const billions = found === null ? Number.NaN : Number(found[1]);
    return Number.isFinite(billions) && billions > 0 ? billions * GUESS_PER_BILLION : null;
  }
  function sizeOf(file) {
    for (const size3 of [at(file, "size"), at(at(file, "lfs"), "size")]) {
      if (typeof size3 === "number" && Number.isFinite(size3) && size3 >= 0) {
        return size3;
      }
    }
    return void 0;
  }
  function smallestVersion(page) {
    const files = at(page, "siblings");
    if (!Array.isArray(files)) {
      return null;
    }
    const byLabel = /* @__PURE__ */ new Map();
    for (const file of files) {
      const path = at(file, "rfilename");
      const size3 = sizeOf(file);
      if (typeof path === "string" && size3 !== void 0 && isModelFile(path)) {
        const label = fileLabel(path).toLowerCase();
        byLabel.set(label, (byLabel.get(label) ?? 0) + size3);
      }
    }
    return byLabel.size === 0 ? null : Math.min(...byLabel.values());
  }
  function hiddenByFit(name, smallest, memory2) {
    const total = memory2.card?.total;
    if (total === null || total === void 0) {
      return false;
    }
    const size3 = smallest === void 0 ? guessBytes(name) : smallest;
    return size3 !== null && size3 * OVERHEAD > total;
  }
  function recommended(versions, memory2) {
    const card3 = memory2.card;
    if (card3 === null || card3 === void 0) {
      return null;
    }
    for (const room of [card3.free, card3.total]) {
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

  // src/screens/discover/search.ts
  var SECTIONS2 = /* @__PURE__ */ new Set(["models", "datasets", "spaces", "collections", "blog", "docs", "posts"]);
  var named = (part2) => part2 !== void 0 && part2 !== "" && !/^\.+$/.test(part2);
  var PAIR = /^([A-Za-z0-9_.-]+)\/([A-Za-z0-9_.-]+)$/;
  function parseInput(text8) {
    const trimmed = text8.trim();
    const link = /^https:\/\/(?:huggingface\.co|hf\.co)\/([^?#]*)/i.exec(trimmed);
    if (link !== null) {
      const parts2 = (link[1] ?? "").split("/").filter((part2) => part2 !== "");
      const from = SECTIONS2.has((parts2[0] ?? "").toLowerCase()) ? 1 : 0;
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
  function chipsAfter(ticked2, pressed) {
    if (pressed === ALL) {
      return [];
    }
    return ticked2.includes(pressed) ? ticked2.filter((one) => one !== pressed) : [...ticked2, pressed];
  }
  var LIMIT = 100;
  function searchPaths(q2, sort, ticked2) {
    const query = new URLSearchParams();
    if (q2 !== "") {
      query.set("q", q2);
    }
    query.set("filter", "gguf");
    query.set("sort", sort);
    query.set("direction", "-1");
    query.set("limit", String(LIMIT));
    query.set("full", "true");
    const tags = CHIPS.filter((chip3) => ticked2.includes(chip3.label)).flatMap((chip3) => chip3.tags);
    const base = `/admin/hf/search?${query.toString()}`;
    return tags.length === 0 ? [base] : tags.map((tag) => `${base}&pipeline_tag=${encodeURIComponent(tag)}`);
  }
  function count3(value) {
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
  function readResult2(value) {
    const raw = at(value, "id") ?? at(value, "modelId");
    const pair = typeof raw === "string" ? /^([^/]+)\/([^/]+)$/.exec(raw) : null;
    if (pair === null || !named(pair[1]) || !named(pair[2])) {
      return void 0;
    }
    return {
      id: pair[0],
      owner: pair[1],
      name: pair[2],
      likes: count3(at(value, "likes")),
      downloads: count3(at(value, "downloads")),
      updated: dateText(at(value, "lastModified"))
    };
  }
  function mergeResults(answers3) {
    const seen = /* @__PURE__ */ new Set();
    const results = [];
    for (const answer of answers3) {
      if (!Array.isArray(answer)) {
        continue;
      }
      for (const item2 of answer) {
        const result = readResult2(item2);
        if (result !== void 0 && !seen.has(result.id.toLowerCase())) {
          seen.add(result.id.toLowerCase());
          results.push(result);
        }
      }
    }
    return results;
  }
  function downloadedRepos(rows3) {
    const repos = /* @__PURE__ */ new Set();
    for (const row3 of rows3) {
      if (row3.downloaded && row3.repo !== null) {
        const colon = row3.repo.lastIndexOf(":");
        repos.add((colon >= 0 ? row3.repo.slice(0, colon) : row3.repo).toLowerCase());
      }
    }
    return repos;
  }
  function headText(head2) {
    if (head2.searching) {
      return "Searching Hugging Face…";
    }
    if (head2.fit !== null) {
      return head2.fit.checking ? `Checking sizes… ${head2.fit.shown} of ${head2.count} so far` : `${head2.fit.shown} of ${head2.count} fit this machine`;
    }
    if (head2.capped) {
      return `Top ${head2.count} results`;
    }
    return `${head2.count} ${head2.count === 1 ? "result" : "results"}`;
  }
  var OWN_MARK = "icons/runvil-icon.png";
  function pictureSource(owner, failed2) {
    return failed2.has(owner) ? OWN_MARK : avatarUrl(owner);
  }
  function avatarUrl(owner) {
    return `https://huggingface.co/api/avatars/${encodeURIComponent(owner)}`;
  }

  // src/screens/discover/versions.ts
  function size2(value) {
    return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : void 0;
  }
  function readVersions(value) {
    const rows3 = loose(value).versions;
    if (!Array.isArray(rows3)) {
      return void 0;
    }
    const versions = [];
    for (const row3 of rows3) {
      const entry = loose(row3);
      const quant = entry.quant;
      const sizeBytes = size2(entry.size_bytes);
      if (typeof quant !== "string" || quant === "" || sizeBytes === void 0) {
        continue;
      }
      const file = entry.file;
      versions.push({
        file: typeof file === "string" ? file : "",
        quant,
        sizeBytes,
        downloadBytes: size2(entry.download_bytes) ?? sizeBytes,
        downloaded: entry.downloaded === true
      });
    }
    return versions.sort((a, b) => a.sizeBytes - b.sizeBytes);
  }
  var MIB = 1024 ** 2;
  var GIB2 = 1024 ** 3;
  function sizeText3(bytes) {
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
    const rows3 = versions.map((version, index) => {
      const source = `${repo}:${version.quant}`;
      const job = runningFor(inputs.jobs, source);
      return {
        source,
        quant: version.quant,
        recommended: index === best,
        parts: partsText(version.file),
        size: sizeText3(version.sizeBytes),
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
    const shown3 = inputs.fitsOnly ? rows3.filter((row3) => row3.fit?.label !== "Too large") : rows3;
    return { rows: shown3, hidden: rows3.length - shown3.length };
  }

  // src/screens/discover/controller.ts
  var TYPE_WAIT_MS = 300;
  var CLICK_WAIT_MS = 150;
  var AT_A_TIME = 6;
  var NAME_MAX2 = 30;
  var NO_MATCH = "No GGUF models match that search.";
  function openDiscover(sources, show2) {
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
    const cards2 = /* @__PURE__ */ new Map();
    let running = /* @__PURE__ */ new Set();
    const cleanup = makeCleanup();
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
    function askCard(result) {
      const id = key(result.id);
      if (cards2.has(id)) {
        return;
      }
      cards2.set(id, null);
      void sources.readme(result.owner, result.name).then((text8) => {
        cards2.set(id, text8);
        update();
      });
    }
    const shownResults = () => fitsOnly ? results.filter((one) => !hiddenByFit(one.name, smallest.get(key(one.id)), sources.memory.now())) : results;
    function update() {
      if (!open) {
        return;
      }
      const shown3 = shownResults();
      if (selected === null || !shown3.some((one) => one.id === selected)) {
        selected = shown3[0]?.id ?? null;
      }
      const chosen = shown3.find((one) => one.id === selected);
      if (chosen !== void 0 && !versions.has(key(chosen.id))) {
        askVersions(chosen);
        void page(chosen).then(update);
      }
      if (chosen !== void 0) {
        askCard(chosen);
      }
      const mine = downloadedRepos(sources.library.now().rows);
      const checking = results.some((one) => !smallest.has(key(one.id)));
      show2({
        sort,
        chips,
        fitsOnly,
        head: headText({ searching, count: results.length, capped, fit: fitsOnly && !searching ? { shown: shown3.length, checking } : null }),
        list: searching || note === null && results.length > 0 ? { kind: "rows", rows: searching ? [] : shown3.map((one) => row3(one, mine)) } : { kind: "note", text: note ?? NO_MATCH },
        details: searching || chosen === void 0 ? null : details2(chosen, mine)
      });
    }
    function row3(result, mine) {
      const characters2 = Array.from(result.name);
      return {
        id: result.id,
        owner: result.owner,
        name: result.name,
        text: characters2.length > NAME_MAX2 ? `${characters2.slice(0, NAME_MAX2).join("")}…` : result.name,
        downloaded: mine.has(key(result.id)),
        likes: result.likes === null ? null : String(result.likes),
        downloads: compact(result.downloads),
        updated: result.updated,
        selected: result.id === selected
      };
    }
    function details2(result, mine) {
      const value = pageValues.get(key(result.id));
      const fresh = value === void 0 ? void 0 : readResult2(value);
      const tags = at(value, "tags");
      const state2 = versions.get(key(result.id)) ?? { kind: "loading" };
      const downloads2 = sources.downloads.now();
      let shown3;
      if (state2.kind === "ok") {
        shown3 = state2.versions.length === 0 ? { kind: "none" } : {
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
        shown3 = state2;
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
        versions: shown3,
        card: cards2.get(key(result.id)) ?? null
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
        const read2 = readResult2(value);
        found = read2 === void 0 ? [] : [read2];
      } else {
        const answers3 = await Promise.all(searchPaths(input.q, sort, chips).map((path) => sources.search(path, signal.signal)));
        const bad = answers3.find((answer) => !answer.ok);
        if (bad !== void 0 && !bad.ok) {
          failed2 = bad.message ?? "";
        } else {
          const values = answers3.map((answer) => answer.ok ? answer.value : void 0);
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
      for (let at3 = 0; at3 < AT_A_TIME; at3 += 1) {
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
    cleanup.watch(sources.library, update);
    cleanup.watch(sources.memory, update);
    cleanup.watch(sources.diskFree, update);
    cleanup.watch(sources.downloads, downloadsChanged);
    search2();
    return {
      type(text8) {
        if (!open) {
          return;
        }
        box = text8;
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
        cleanup.run();
      }
    };
  }

  // node_modules/dompurify/dist/purify.es.mjs
  function _OverloadYield(e, d) {
    this.v = e, this.k = d;
  }
  function _arrayLikeToArray(r, a) {
    (null == a || a > r.length) && (a = r.length);
    for (var e = 0, n = Array(a); e < a; e++) n[e] = r[e];
    return n;
  }
  function _arrayWithHoles(r) {
    if (Array.isArray(r)) return r;
  }
  function _iterableToArrayLimit(r, l3) {
    var t = null == r ? null : "undefined" != typeof Symbol && r[Symbol.iterator] || r["@@iterator"];
    if (null != t) {
      var e, n, i, u, a = [], f = true, o = false;
      try {
        if (i = (t = t.call(r)).next, 0 === l3) {
          if (Object(t) !== t) return;
          f = false;
        } else for (; !(f = (e = i.call(t)).done) && (a.push(e.value), a.length !== l3); f = true) ;
      } catch (r2) {
        o = true, n = r2;
      } finally {
        try {
          if (!f && null != t.return && (u = t.return(), Object(u) !== u)) return;
        } finally {
          if (o) throw n;
        }
      }
      return a;
    }
  }
  function _nonIterableRest() {
    throw new TypeError("Invalid attempt to destructure non-iterable instance.\nIn order to be iterable, non-array objects must have a [Symbol.iterator]() method.");
  }
  function _slicedToArray(r, e) {
    return _arrayWithHoles(r) || _iterableToArrayLimit(r, e) || _unsupportedIterableToArray(r, e) || _nonIterableRest();
  }
  function _unsupportedIterableToArray(r, a) {
    if (r) {
      if ("string" == typeof r) return _arrayLikeToArray(r, a);
      var t = {}.toString.call(r).slice(8, -1);
      return "Object" === t && r.constructor && (t = r.constructor.name), "Map" === t || "Set" === t ? Array.from(r) : "Arguments" === t || /^(?:Ui|I)nt(?:8|16|32)(?:Clamped)?Array$/.test(t) ? _arrayLikeToArray(r, a) : void 0;
    }
  }
  function AsyncGenerator(e) {
    var t, n;
    function resume(t2, n2) {
      try {
        var r = e[t2](n2), o = r.value, u = o instanceof _OverloadYield;
        Promise.resolve(u ? o.v : o).then(function(n3) {
          if (u) {
            var i = "return" === t2 && o.k ? t2 : "next";
            if (!o.k || n3.done) return resume(i, n3);
            n3 = e[i](n3).value;
          }
          settle(!!r.done, n3);
        }, function(e2) {
          resume("throw", e2);
        });
      } catch (e2) {
        settle(2, e2);
      }
    }
    function settle(e2, r) {
      2 === e2 ? t.reject(r) : t.resolve({
        value: r,
        done: e2
      }), (t = t.next) ? resume(t.key, t.arg) : n = null;
    }
    this._invoke = function(e2, r) {
      return new Promise(function(o, u) {
        var i = {
          key: e2,
          arg: r,
          resolve: o,
          reject: u,
          next: null
        };
        n ? n = n.next = i : (t = n = i, resume(e2, r));
      });
    }, "function" != typeof e.return && (this.return = void 0);
  }
  AsyncGenerator.prototype["function" == typeof Symbol && Symbol.asyncIterator || "@@asyncIterator"] = function() {
    return this;
  }, AsyncGenerator.prototype.next = function(e) {
    return this._invoke("next", e);
  }, AsyncGenerator.prototype.throw = function(e) {
    return this._invoke("throw", e);
  }, AsyncGenerator.prototype.return = function(e) {
    return this._invoke("return", e);
  };
  var entries = Object.entries;
  var objectKeys = Object.keys;
  var setPrototypeOf = Object.setPrototypeOf;
  var isFrozen = Object.isFrozen;
  var getPrototypeOf = Object.getPrototypeOf;
  var getOwnPropertyDescriptor = Object.getOwnPropertyDescriptor;
  var freeze = Object.freeze;
  var seal = Object.seal;
  var create = Object.create;
  var _ref = typeof Reflect !== "undefined" && Reflect;
  var apply = _ref.apply;
  var construct = _ref.construct;
  if (!freeze) freeze = function freeze2(x2) {
    return x2;
  };
  if (!seal) seal = function seal2(x2) {
    return x2;
  };
  if (!apply) apply = function apply2(func, thisArg) {
    for (var _len = arguments.length, args = new Array(_len > 2 ? _len - 2 : 0), _key = 2; _key < _len; _key++) args[_key - 2] = arguments[_key];
    return func.apply(thisArg, args);
  };
  if (!construct) construct = function construct2(Func) {
    for (var _len2 = arguments.length, args = new Array(_len2 > 1 ? _len2 - 1 : 0), _key2 = 1; _key2 < _len2; _key2++) args[_key2 - 1] = arguments[_key2];
    return new Func(...args);
  };
  var arrayForEach = unapply(Array.prototype.forEach);
  var arrayLastIndexOf = unapply(Array.prototype.lastIndexOf);
  var arrayPop = unapply(Array.prototype.pop);
  var arrayPush = unapply(Array.prototype.push);
  var arraySlice = unapply(Array.prototype.slice);
  var arraySplice = unapply(Array.prototype.splice);
  var arrayIsArray = Array.isArray;
  var setCreate = unconstruct(Set);
  var setAdd = unapply(Set.prototype.add);
  var setHas = unapply(Set.prototype.has);
  var stringToLowerCase = unapply(String.prototype.toLowerCase);
  var stringToString = unapply(String.prototype.toString);
  var stringMatch = unapply(String.prototype.match);
  var stringReplace = unapply(String.prototype.replace);
  var stringIndexOf = unapply(String.prototype.indexOf);
  var stringTrim = unapply(String.prototype.trim);
  var numberToString = unapply(Number.prototype.toString);
  var booleanToString = unapply(Boolean.prototype.toString);
  var bigintToString = typeof BigInt === "undefined" ? null : unapply(BigInt.prototype.toString);
  var symbolToString = typeof Symbol === "undefined" ? null : unapply(Symbol.prototype.toString);
  var objectHasOwnProperty = unapply(Object.prototype.hasOwnProperty);
  var objectToString = unapply(Object.prototype.toString);
  var regExpTestRaw = RegExp.prototype.test;
  var regExpTest = function regExpTest2(regExp, value) {
    if (regExp instanceof RegExp) regExp.lastIndex = 0;
    return apply(regExpTestRaw, regExp, [value]);
  };
  var typeErrorCreate = unconstruct(TypeError);
  function unapply(func) {
    return function(thisArg) {
      for (var _len3 = arguments.length, args = new Array(_len3 > 1 ? _len3 - 1 : 0), _key3 = 1; _key3 < _len3; _key3++) args[_key3 - 1] = arguments[_key3];
      return apply(func, thisArg, args);
    };
  }
  function unconstruct(Func) {
    return function() {
      for (var _len4 = arguments.length, args = new Array(_len4), _key4 = 0; _key4 < _len4; _key4++) args[_key4] = arguments[_key4];
      return construct(Func, args);
    };
  }
  function addToSet(set, array) {
    let transformCaseFunc = arguments.length > 2 && arguments[2] !== void 0 ? arguments[2] : stringToLowerCase;
    if (setPrototypeOf) setPrototypeOf(set, null);
    if (!arrayIsArray(array)) return set;
    let l3 = array.length;
    while (l3--) {
      let element2 = array[l3];
      if (typeof element2 === "string") {
        const lcElement = transformCaseFunc(element2);
        if (lcElement !== element2) {
          if (!isFrozen(array)) array[l3] = lcElement;
          element2 = lcElement;
        }
      }
      set[element2] = true;
    }
    return set;
  }
  function cleanArray(array) {
    for (let index = 0; index < array.length; index++) if (!objectHasOwnProperty(array, index)) array[index] = null;
    return array;
  }
  function clone(object) {
    const newObject = create(null);
    for (const _ref2 of entries(object)) {
      var _ref3 = _slicedToArray(_ref2, 2);
      const property = _ref3[0];
      const value = _ref3[1];
      if (objectHasOwnProperty(object, property)) {
        if (arrayIsArray(value)) newObject[property] = cleanArray(value);
        else if (value && typeof value === "object" && value.constructor === Object) newObject[property] = clone(value);
        else newObject[property] = value;
      }
    }
    return newObject;
  }
  function cloneSet(set) {
    const newSet = create(null);
    const keys = objectKeys(set);
    let l3 = keys.length;
    while (l3--) newSet[keys[l3]] = set[keys[l3]];
    return newSet;
  }
  function stringifyValue(value) {
    switch (typeof value) {
      case "string":
        return value;
      case "number":
        return numberToString(value);
      case "boolean":
        return booleanToString(value);
      case "bigint":
        return bigintToString ? bigintToString(value) : "0";
      case "symbol":
        return symbolToString ? symbolToString(value) : "Symbol()";
      case "undefined":
        return objectToString(value);
      case "function":
      case "object": {
        if (value === null) return objectToString(value);
        const valueAsRecord = value;
        const valueToString = lookupGetter(valueAsRecord, "toString");
        if (typeof valueToString === "function") {
          const stringified = valueToString(valueAsRecord);
          return typeof stringified === "string" ? stringified : objectToString(stringified);
        }
        return objectToString(value);
      }
      default:
        return objectToString(value);
    }
  }
  function lookupGetter(object, prop) {
    while (object !== null) {
      const desc = getOwnPropertyDescriptor(object, prop);
      if (desc) {
        if (desc.get) return unapply(desc.get);
        if (typeof desc.value === "function") return unapply(desc.value);
      }
      object = getPrototypeOf(object);
    }
    function fallbackValue() {
      return null;
    }
    return fallbackValue;
  }
  function lookupAccessor(object, prop) {
    while (object !== null) {
      const desc = getOwnPropertyDescriptor(object, prop);
      if (desc) return desc.get ? unapply(desc.get) : null;
      object = getPrototypeOf(object);
    }
    return null;
  }
  function isRegex(value) {
    if (!value) return false;
    try {
      regExpTest(value, "");
      return true;
    } catch (_unused) {
      return false;
    }
  }
  var html$1 = freeze([
    "a",
    "abbr",
    "acronym",
    "address",
    "area",
    "article",
    "aside",
    "audio",
    "b",
    "bdi",
    "bdo",
    "big",
    "blink",
    "blockquote",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "center",
    "cite",
    "code",
    "col",
    "colgroup",
    "content",
    "data",
    "datalist",
    "dd",
    "decorator",
    "del",
    "details",
    "dfn",
    "dialog",
    "dir",
    "div",
    "dl",
    "dt",
    "element",
    "em",
    "fieldset",
    "figcaption",
    "figure",
    "font",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hgroup",
    "hr",
    "html",
    "i",
    "img",
    "input",
    "ins",
    "kbd",
    "label",
    "legend",
    "li",
    "main",
    "map",
    "mark",
    "marquee",
    "menu",
    "menuitem",
    "meter",
    "nav",
    "nobr",
    "ol",
    "optgroup",
    "option",
    "output",
    "p",
    "picture",
    "pre",
    "progress",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "samp",
    "search",
    "section",
    "select",
    "shadow",
    "slot",
    "small",
    "source",
    "spacer",
    "span",
    "strike",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "tr",
    "track",
    "tt",
    "u",
    "ul",
    "var",
    "video",
    "wbr"
  ]);
  var svg$1 = freeze([
    "svg",
    "a",
    "altglyph",
    "altglyphdef",
    "altglyphitem",
    "animatecolor",
    "animatemotion",
    "animatetransform",
    "circle",
    "clippath",
    "defs",
    "desc",
    "ellipse",
    "filter",
    "font",
    "g",
    "glyph",
    "glyphref",
    "hkern",
    "image",
    "line",
    "lineargradient",
    "marker",
    "mask",
    "metadata",
    "mpath",
    "path",
    "pattern",
    "polygon",
    "polyline",
    "radialgradient",
    "rect",
    "stop",
    "style",
    "switch",
    "symbol",
    "text",
    "textpath",
    "title",
    "tref",
    "tspan",
    "view",
    "vkern"
  ]);
  var svgFilters = freeze([
    "feBlend",
    "feColorMatrix",
    "feComponentTransfer",
    "feComposite",
    "feConvolveMatrix",
    "feDiffuseLighting",
    "feDisplacementMap",
    "feDistantLight",
    "feDropShadow",
    "feFlood",
    "feFuncA",
    "feFuncB",
    "feFuncG",
    "feFuncR",
    "feGaussianBlur",
    "feImage",
    "feMerge",
    "feMergeNode",
    "feMorphology",
    "feOffset",
    "fePointLight",
    "feSpecularLighting",
    "feSpotLight",
    "feTile",
    "feTurbulence"
  ]);
  var svgDisallowed = freeze([
    "animate",
    "color-profile",
    "cursor",
    "discard",
    "font-face",
    "font-face-format",
    "font-face-name",
    "font-face-src",
    "font-face-uri",
    "foreignobject",
    "hatch",
    "hatchpath",
    "mesh",
    "meshgradient",
    "meshpatch",
    "meshrow",
    "missing-glyph",
    "script",
    "set",
    "solidcolor",
    "unknown",
    "use"
  ]);
  var mathMl$1 = freeze([
    "math",
    "menclose",
    "merror",
    "mfenced",
    "mfrac",
    "mglyph",
    "mi",
    "mlabeledtr",
    "mmultiscripts",
    "mn",
    "mo",
    "mover",
    "mpadded",
    "mphantom",
    "mroot",
    "mrow",
    "ms",
    "mspace",
    "msqrt",
    "mstyle",
    "msub",
    "msup",
    "msubsup",
    "mtable",
    "mtd",
    "mtext",
    "mtr",
    "munder",
    "munderover",
    "mprescripts"
  ]);
  var mathMlDisallowed = freeze([
    "maction",
    "maligngroup",
    "malignmark",
    "mlongdiv",
    "mscarries",
    "mscarry",
    "msgroup",
    "mstack",
    "msline",
    "msrow",
    "semantics",
    "annotation",
    "annotation-xml",
    "mprescripts",
    "none"
  ]);
  var text5 = freeze(["#text"]);
  var html = freeze([
    "accept",
    "action",
    "align",
    "alt",
    "autocapitalize",
    "autocomplete",
    "autopictureinpicture",
    "autoplay",
    "background",
    "bgcolor",
    "border",
    "capture",
    "cellpadding",
    "cellspacing",
    "checked",
    "cite",
    "class",
    "clear",
    "color",
    "cols",
    "colspan",
    "command",
    "commandfor",
    "controls",
    "controlslist",
    "coords",
    "crossorigin",
    "datetime",
    "decoding",
    "default",
    "dir",
    "disabled",
    "disablepictureinpicture",
    "disableremoteplayback",
    "download",
    "draggable",
    "enctype",
    "enterkeyhint",
    "exportparts",
    "face",
    "for",
    "headers",
    "height",
    "hidden",
    "high",
    "href",
    "hreflang",
    "id",
    "inert",
    "inputmode",
    "integrity",
    "ismap",
    "kind",
    "label",
    "lang",
    "list",
    "loading",
    "loop",
    "low",
    "max",
    "maxlength",
    "media",
    "method",
    "min",
    "minlength",
    "multiple",
    "muted",
    "name",
    "nonce",
    "noshade",
    "novalidate",
    "nowrap",
    "open",
    "optimum",
    "part",
    "pattern",
    "placeholder",
    "playsinline",
    "popover",
    "popovertarget",
    "popovertargetaction",
    "poster",
    "preload",
    "pubdate",
    "radiogroup",
    "readonly",
    "rel",
    "required",
    "rev",
    "reversed",
    "role",
    "rows",
    "rowspan",
    "spellcheck",
    "scope",
    "selected",
    "shape",
    "size",
    "sizes",
    "slot",
    "span",
    "srclang",
    "start",
    "src",
    "srcset",
    "step",
    "style",
    "summary",
    "tabindex",
    "title",
    "translate",
    "type",
    "usemap",
    "valign",
    "value",
    "width",
    "wrap",
    "xmlns"
  ]);
  var svg = freeze([
    "accent-height",
    "accumulate",
    "additive",
    "alignment-baseline",
    "amplitude",
    "ascent",
    "attributename",
    "attributetype",
    "azimuth",
    "basefrequency",
    "baseline-shift",
    "begin",
    "bias",
    "by",
    "class",
    "clip",
    "clippathunits",
    "clip-path",
    "clip-rule",
    "color",
    "color-interpolation",
    "color-interpolation-filters",
    "color-profile",
    "color-rendering",
    "cx",
    "cy",
    "d",
    "dx",
    "dy",
    "diffuseconstant",
    "direction",
    "display",
    "divisor",
    "dominant-baseline",
    "dur",
    "edgemode",
    "elevation",
    "end",
    "exponent",
    "fill",
    "fill-opacity",
    "fill-rule",
    "filter",
    "filterunits",
    "flood-color",
    "flood-opacity",
    "font-family",
    "font-size",
    "font-size-adjust",
    "font-stretch",
    "font-style",
    "font-variant",
    "font-weight",
    "fx",
    "fy",
    "g1",
    "g2",
    "glyph-name",
    "glyphref",
    "gradientunits",
    "gradienttransform",
    "height",
    "href",
    "id",
    "image-rendering",
    "in",
    "in2",
    "intercept",
    "k",
    "k1",
    "k2",
    "k3",
    "k4",
    "kerning",
    "keypoints",
    "keysplines",
    "keytimes",
    "lang",
    "lengthadjust",
    "letter-spacing",
    "kernelmatrix",
    "kernelunitlength",
    "lighting-color",
    "local",
    "marker-end",
    "marker-mid",
    "marker-start",
    "markerheight",
    "markerunits",
    "markerwidth",
    "maskcontentunits",
    "maskunits",
    "max",
    "mask",
    "mask-type",
    "media",
    "method",
    "mode",
    "min",
    "name",
    "numoctaves",
    "offset",
    "operator",
    "opacity",
    "order",
    "orient",
    "orientation",
    "origin",
    "overflow",
    "paint-order",
    "path",
    "pathlength",
    "patterncontentunits",
    "patterntransform",
    "patternunits",
    "pointer-events",
    "points",
    "preservealpha",
    "preserveaspectratio",
    "primitiveunits",
    "r",
    "rx",
    "ry",
    "radius",
    "refx",
    "refy",
    "repeatcount",
    "repeatdur",
    "restart",
    "result",
    "rotate",
    "scale",
    "seed",
    "shape-rendering",
    "slope",
    "specularconstant",
    "specularexponent",
    "spreadmethod",
    "startoffset",
    "stddeviation",
    "stitchtiles",
    "stop-color",
    "stop-opacity",
    "stroke-dasharray",
    "stroke-dashoffset",
    "stroke-linecap",
    "stroke-linejoin",
    "stroke-miterlimit",
    "stroke-opacity",
    "stroke",
    "stroke-width",
    "style",
    "surfacescale",
    "systemlanguage",
    "tabindex",
    "tablevalues",
    "targetx",
    "targety",
    "transform",
    "transform-origin",
    "text-anchor",
    "text-decoration",
    "text-orientation",
    "text-rendering",
    "textlength",
    "type",
    "u1",
    "u2",
    "unicode",
    "values",
    "vector-effect",
    "viewbox",
    "visibility",
    "version",
    "vert-adv-y",
    "vert-origin-x",
    "vert-origin-y",
    "width",
    "word-spacing",
    "wrap",
    "writing-mode",
    "xchannelselector",
    "ychannelselector",
    "x",
    "x1",
    "x2",
    "xmlns",
    "y",
    "y1",
    "y2",
    "z",
    "zoomandpan"
  ]);
  var mathMl = freeze([
    "accent",
    "accentunder",
    "align",
    "bevelled",
    "close",
    "columnalign",
    "columnlines",
    "columnspacing",
    "columnspan",
    "denomalign",
    "depth",
    "dir",
    "display",
    "displaystyle",
    "encoding",
    "fence",
    "frame",
    "height",
    "href",
    "id",
    "largeop",
    "length",
    "linethickness",
    "lquote",
    "lspace",
    "mathbackground",
    "mathcolor",
    "mathsize",
    "mathvariant",
    "maxsize",
    "minsize",
    "movablelimits",
    "notation",
    "numalign",
    "open",
    "rowalign",
    "rowlines",
    "rowspacing",
    "rowspan",
    "rspace",
    "rquote",
    "scriptlevel",
    "scriptminsize",
    "scriptsizemultiplier",
    "selection",
    "separator",
    "separators",
    "stretchy",
    "subscriptshift",
    "supscriptshift",
    "symmetric",
    "voffset",
    "width",
    "xmlns"
  ]);
  var xml = freeze([
    "xlink:href",
    "xml:id",
    "xlink:title",
    "xml:space",
    "xmlns:xlink"
  ]);
  var MUSTACHE_EXPR = seal(/{{[\w\W]*|^[\w\W]*}}/g);
  var ERB_EXPR = seal(/<%[\w\W]*|^[\w\W]*%>/g);
  var TMPLIT_EXPR = seal(/\${[\w\W]*/g);
  var TMPL_MARKER_SERIALIZED = seal(/{{|}}|\${|<%|%>|&lt;%|%&gt;/);
  var DATA_ATTR = seal(/^data-[\-\w.\u00B7-\uFFFF]+$/);
  var ARIA_ATTR = seal(/^aria-[\-\w]+$/);
  var IS_ALLOWED_URI = seal(/^(?:(?:(?:f|ht)tps?|mailto|tel|callto|sms|cid|xmpp|matrix):|[^a-z]|[a-z+.\-]+(?:[^a-z+.\-:]|$))/i);
  var IS_SCRIPT_OR_DATA = seal(/^(?:\w+script|data):/i);
  var ATTR_WHITESPACE = seal(/[\u0000-\u0020\u00A0\u1680\u180E\u2000-\u2029\u205F\u3000]/g);
  var DOCTYPE_NAME = seal(/^html$/i);
  var CUSTOM_ELEMENT = seal(/^[a-z][.\w]*(-[.\w]+)+$/i);
  var ELEMENT_MARKUP_PROBE = seal(/<[/\w!]/g);
  var COMMENT_MARKUP_PROBE = seal(/<[/\w]/g);
  var FALLBACK_TAG_CLOSE = seal(/<\/no(script|embed|frames)/i);
  var SELF_CLOSING_TAG = seal(/\/>/i);
  var ATTR_VALUE_BREAKOUT = seal(/((--!?|])>)|<\/(style|script|title|xmp|textarea|noscript|iframe|noembed|noframes)/i);
  var LEADING_WHITESPACE = seal(/^[\r\n\t ]+/);
  var NODE_TYPE = {
    element: 1,
    text: 3,
    processingInstruction: 7,
    comment: 8,
    document: 9,
    documentFragment: 11
  };
  var LITERAL_TEXT_ELEMENTS = freeze(addToSet({}, [
    "style",
    "script",
    "xmp",
    "iframe",
    "noembed",
    "noframes",
    "plaintext",
    "noscript"
  ]));
  var getGlobal = function getGlobal2() {
    return typeof window === "undefined" ? null : window;
  };
  var _createTrustedTypesPolicy = function _createTrustedTypesPolicy2(trustedTypes, purifyHostElement) {
    if (typeof trustedTypes !== "object" || typeof trustedTypes.createPolicy !== "function") return null;
    let suffix = null;
    const ATTR_NAME = "data-tt-policy-suffix";
    if (purifyHostElement && purifyHostElement.hasAttribute(ATTR_NAME)) suffix = purifyHostElement.getAttribute(ATTR_NAME);
    const policyName = "dompurify" + (suffix ? "#" + suffix : "");
    try {
      return trustedTypes.createPolicy(policyName, {
        createHTML(html2) {
          return html2;
        },
        createScriptURL(scriptUrl) {
          return scriptUrl;
        }
      });
    } catch (_2) {
      console.warn("TrustedTypes policy " + policyName + " could not be created.");
      return null;
    }
  };
  var _createHooksMap = function _createHooksMap2() {
    return {
      afterSanitizeAttributes: [],
      afterSanitizeElements: [],
      afterSanitizeShadowDOM: [],
      beforeSanitizeAttributes: [],
      beforeSanitizeElements: [],
      beforeSanitizeShadowDOM: [],
      uponSanitizeAttribute: [],
      uponSanitizeElement: [],
      uponSanitizeShadowNode: []
    };
  };
  var _resolveSetOption = function _resolveSetOption2(cfg, key, fallback, options) {
    return objectHasOwnProperty(cfg, key) && arrayIsArray(cfg[key]) ? addToSet(options.base ? cloneSet(options.base) : {}, cfg[key], options.transform) : fallback;
  };
  var _resolveObjectOption = function _resolveObjectOption2(cfg, key, fallback) {
    const value = objectHasOwnProperty(cfg, key) ? cfg[key] : void 0;
    return value && typeof value === "object" ? clone(value) : fallback;
  };
  function createDOMPurify() {
    let window2 = arguments.length > 0 && arguments[0] !== void 0 ? arguments[0] : getGlobal();
    const DOMPurify = (root) => createDOMPurify(root);
    DOMPurify.version = "3.4.18";
    DOMPurify.removed = [];
    if (!window2 || !window2.document || window2.document.nodeType !== NODE_TYPE.document || !window2.Element) {
      DOMPurify.isSupported = false;
      return DOMPurify;
    }
    let document2 = window2.document;
    const originalDocument = document2;
    const currentScript = originalDocument.currentScript;
    const HTMLTemplateElement = window2.HTMLTemplateElement, Node = window2.Node, Element = window2.Element, NodeFilter = window2.NodeFilter, DOMParser = window2.DOMParser, trustedTypes = window2.trustedTypes;
    const ElementPrototype = Element.prototype;
    const cloneNode = lookupGetter(ElementPrototype, "cloneNode");
    const remove = lookupGetter(ElementPrototype, "remove");
    const removeAttributeNode = lookupGetter(ElementPrototype, "removeAttributeNode");
    const getNextSibling = lookupGetter(ElementPrototype, "nextSibling");
    const getChildNodes = lookupGetter(ElementPrototype, "childNodes");
    const getParentNode = lookupGetter(ElementPrototype, "parentNode");
    const getShadowRoot = lookupGetter(ElementPrototype, "shadowRoot");
    const getAttributes = lookupGetter(ElementPrototype, "attributes");
    const getNodeType = Node && Node.prototype ? lookupGetter(Node.prototype, "nodeType") : null;
    const getNodeName = Node && Node.prototype ? lookupGetter(Node.prototype, "nodeName") : null;
    const getOwnerDocument = Node && Node.prototype ? lookupGetter(Node.prototype, "ownerDocument") : null;
    const _readNodeType = function _readNodeType2(node) {
      return getNodeType ? getNodeType(node) : node.nodeType;
    };
    const _readNodeName = function _readNodeName2(node) {
      return getNodeName ? getNodeName(node) : node.nodeName;
    };
    const getNamespaceURI = lookupAccessor(ElementPrototype, "namespaceURI");
    const _readNamespaceURI = function _readNamespaceURI2(element2) {
      return getNamespaceURI ? getNamespaceURI(element2) : element2.namespaceURI;
    };
    if (typeof HTMLTemplateElement === "function") {
      const template = document2.createElement("template");
      if (template.content && template.content.ownerDocument) document2 = template.content.ownerDocument;
    }
    let trustedTypesPolicy;
    let emptyHTML = "";
    let defaultTrustedTypesPolicy;
    let defaultTrustedTypesPolicyResolved = false;
    let IN_TRUSTED_TYPES_POLICY = 0;
    const _assertNotInTrustedTypesPolicy = function _assertNotInTrustedTypesPolicy2() {
      if (IN_TRUSTED_TYPES_POLICY > 0) throw typeErrorCreate('A configured TRUSTED_TYPES_POLICY callback (createHTML or createScriptURL) must not call DOMPurify.sanitize, as that causes infinite recursion. Do not pass a policy whose callbacks wrap DOMPurify as TRUSTED_TYPES_POLICY; see the "DOMPurify and Trusted Types" section of the README.');
    };
    const _createTrustedHTML = function _createTrustedHTML2(html2) {
      _assertNotInTrustedTypesPolicy();
      IN_TRUSTED_TYPES_POLICY++;
      try {
        return trustedTypesPolicy.createHTML(html2);
      } finally {
        IN_TRUSTED_TYPES_POLICY--;
      }
    };
    const _signOutput = function _signOutput2(html2) {
      return trustedTypesPolicy && RETURN_TRUSTED_TYPE ? _createTrustedHTML(html2) : html2;
    };
    const _createTrustedScriptURL = function _createTrustedScriptURL2(scriptUrl) {
      _assertNotInTrustedTypesPolicy();
      IN_TRUSTED_TYPES_POLICY++;
      try {
        return trustedTypesPolicy.createScriptURL(scriptUrl);
      } finally {
        IN_TRUSTED_TYPES_POLICY--;
      }
    };
    const _getDefaultTrustedTypesPolicy = function _getDefaultTrustedTypesPolicy2() {
      if (!defaultTrustedTypesPolicyResolved) {
        defaultTrustedTypesPolicy = _createTrustedTypesPolicy(trustedTypes, currentScript);
        defaultTrustedTypesPolicyResolved = true;
      }
      return defaultTrustedTypesPolicy;
    };
    const _document = document2, implementation = _document.implementation, createNodeIterator = _document.createNodeIterator, createDocumentFragment = _document.createDocumentFragment, getElementsByTagName = _document.getElementsByTagName;
    const importNode = originalDocument.importNode;
    let hooks = _createHooksMap();
    DOMPurify.isSupported = typeof entries === "function" && typeof getParentNode === "function" && implementation && implementation.createHTMLDocument !== void 0;
    const MUSTACHE_EXPR$1 = MUSTACHE_EXPR, ERB_EXPR$1 = ERB_EXPR, TMPLIT_EXPR$1 = TMPLIT_EXPR, DATA_ATTR$1 = DATA_ATTR, ARIA_ATTR$1 = ARIA_ATTR, IS_SCRIPT_OR_DATA$1 = IS_SCRIPT_OR_DATA, ATTR_WHITESPACE$1 = ATTR_WHITESPACE, CUSTOM_ELEMENT$1 = CUSTOM_ELEMENT;
    let IS_ALLOWED_URI$1 = IS_ALLOWED_URI;
    let ALLOWED_TAGS = null;
    const DEFAULT_ALLOWED_TAGS = addToSet({}, [
      ...html$1,
      ...svg$1,
      ...svgFilters,
      ...mathMl$1,
      ...text5
    ]);
    let ALLOWED_ATTR = null;
    const DEFAULT_ALLOWED_ATTR = addToSet({}, [
      ...html,
      ...svg,
      ...mathMl,
      ...xml
    ]);
    let CUSTOM_ELEMENT_HANDLING = null;
    let FORBID_TAGS = null;
    let FORBID_ATTR = null;
    const EXTRA_ELEMENT_HANDLING = Object.seal(create(null, {
      tagCheck: {
        writable: true,
        configurable: false,
        enumerable: true,
        value: null
      },
      attributeCheck: {
        writable: true,
        configurable: false,
        enumerable: true,
        value: null
      }
    }));
    let ALLOW_ARIA_ATTR = true;
    let ALLOW_DATA_ATTR = true;
    let ALLOW_UNKNOWN_PROTOCOLS = false;
    let ALLOW_SELF_CLOSE_IN_ATTR = true;
    let SAFE_FOR_TEMPLATES = false;
    let SAFE_FOR_XML = true;
    let WHOLE_DOCUMENT = false;
    let SET_CONFIG = false;
    let SET_CONFIG_ALLOWED_TAGS = null;
    let SET_CONFIG_ALLOWED_ATTR = null;
    let FORCE_BODY = false;
    let RETURN_DOM = false;
    let RETURN_DOM_FRAGMENT = false;
    let RETURN_TRUSTED_TYPE = false;
    let SANITIZE_DOM = true;
    let SANITIZE_NAMED_PROPS = false;
    const SANITIZE_NAMED_PROPS_PREFIX = "user-content-";
    let KEEP_CONTENT = true;
    let IN_PLACE = false;
    let IN_PLACE_VISITED = null;
    let USE_PROFILES = false;
    let FORBID_CONTENTS = null;
    const DEFAULT_FORBID_CONTENTS = addToSet({}, [
      "annotation-xml",
      "audio",
      "colgroup",
      "desc",
      "foreignobject",
      "head",
      "iframe",
      "math",
      "mi",
      "mn",
      "mo",
      "ms",
      "mtext",
      "noembed",
      "noframes",
      "noscript",
      "plaintext",
      "script",
      "selectedcontent",
      "style",
      "svg",
      "template",
      "thead",
      "title",
      "video",
      "xmp"
    ]);
    let DATA_URI_TAGS = null;
    const DEFAULT_DATA_URI_TAGS = addToSet({}, [
      "audio",
      "video",
      "img",
      "source",
      "image",
      "track"
    ]);
    let URI_SAFE_ATTRIBUTES = null;
    const DEFAULT_URI_SAFE_ATTRIBUTES = addToSet({}, [
      "alt",
      "class",
      "for",
      "id",
      "label",
      "name",
      "pattern",
      "placeholder",
      "role",
      "summary",
      "title",
      "value",
      "style",
      "xmlns"
    ]);
    const MATHML_NAMESPACE = "http://www.w3.org/1998/Math/MathML";
    const SVG_NAMESPACE = "http://www.w3.org/2000/svg";
    const HTML_NAMESPACE = "http://www.w3.org/1999/xhtml";
    let NAMESPACE = HTML_NAMESPACE;
    let IS_EMPTY_INPUT = false;
    let ALLOWED_NAMESPACES = null;
    const DEFAULT_ALLOWED_NAMESPACES = addToSet({}, [
      MATHML_NAMESPACE,
      SVG_NAMESPACE,
      HTML_NAMESPACE
    ], stringToString);
    const DEFAULT_MATHML_TEXT_INTEGRATION_POINTS = freeze(addToSet({}, [
      "mi",
      "mo",
      "mn",
      "ms",
      "mtext"
    ]));
    let MATHML_TEXT_INTEGRATION_POINTS = null;
    const DEFAULT_HTML_INTEGRATION_POINTS = freeze(addToSet({}, ["annotation-xml"]));
    let HTML_INTEGRATION_POINTS = null;
    const DEFAULT_CUSTOM_ELEMENT_HANDLING = freeze(create(null));
    const COMMON_SVG_AND_HTML_ELEMENTS = addToSet({}, [
      "title",
      "style",
      "font",
      "a",
      "script"
    ]);
    let PARSER_MEDIA_TYPE = null;
    const SUPPORTED_PARSER_MEDIA_TYPES = ["application/xhtml+xml", "text/html"];
    const DEFAULT_PARSER_MEDIA_TYPE = "text/html";
    let transformCaseFunc = null;
    let CONFIG8 = null;
    const formElement = document2.createElement("form");
    const isRegexOrFunction = function isRegexOrFunction2(testValue) {
      return testValue instanceof RegExp || testValue instanceof Function;
    };
    const _parseConfig = function _parseConfig2() {
      let cfg = arguments.length > 0 && arguments[0] !== void 0 ? arguments[0] : {};
      if (!cfg || typeof cfg !== "object") cfg = {};
      cfg = clone(cfg);
      PARSER_MEDIA_TYPE = SUPPORTED_PARSER_MEDIA_TYPES.indexOf(cfg.PARSER_MEDIA_TYPE) === -1 ? DEFAULT_PARSER_MEDIA_TYPE : cfg.PARSER_MEDIA_TYPE;
      transformCaseFunc = PARSER_MEDIA_TYPE === "application/xhtml+xml" ? stringToString : stringToLowerCase;
      ALLOWED_TAGS = _resolveSetOption(cfg, "ALLOWED_TAGS", DEFAULT_ALLOWED_TAGS, { transform: transformCaseFunc });
      ALLOWED_ATTR = _resolveSetOption(cfg, "ALLOWED_ATTR", DEFAULT_ALLOWED_ATTR, { transform: transformCaseFunc });
      ALLOWED_NAMESPACES = _resolveSetOption(cfg, "ALLOWED_NAMESPACES", DEFAULT_ALLOWED_NAMESPACES, { transform: stringToString });
      URI_SAFE_ATTRIBUTES = _resolveSetOption(cfg, "ADD_URI_SAFE_ATTR", DEFAULT_URI_SAFE_ATTRIBUTES, {
        transform: transformCaseFunc,
        base: DEFAULT_URI_SAFE_ATTRIBUTES
      });
      DATA_URI_TAGS = _resolveSetOption(cfg, "ADD_DATA_URI_TAGS", DEFAULT_DATA_URI_TAGS, {
        transform: transformCaseFunc,
        base: DEFAULT_DATA_URI_TAGS
      });
      FORBID_CONTENTS = _resolveSetOption(cfg, "FORBID_CONTENTS", DEFAULT_FORBID_CONTENTS, { transform: transformCaseFunc });
      FORBID_TAGS = _resolveSetOption(cfg, "FORBID_TAGS", create(null), { transform: transformCaseFunc });
      FORBID_ATTR = _resolveSetOption(cfg, "FORBID_ATTR", create(null), { transform: transformCaseFunc });
      USE_PROFILES = objectHasOwnProperty(cfg, "USE_PROFILES") ? cfg.USE_PROFILES && typeof cfg.USE_PROFILES === "object" ? clone(cfg.USE_PROFILES) : cfg.USE_PROFILES : false;
      ALLOW_ARIA_ATTR = cfg.ALLOW_ARIA_ATTR !== false;
      ALLOW_DATA_ATTR = cfg.ALLOW_DATA_ATTR !== false;
      ALLOW_UNKNOWN_PROTOCOLS = cfg.ALLOW_UNKNOWN_PROTOCOLS || false;
      ALLOW_SELF_CLOSE_IN_ATTR = cfg.ALLOW_SELF_CLOSE_IN_ATTR !== false;
      SAFE_FOR_TEMPLATES = cfg.SAFE_FOR_TEMPLATES || false;
      SAFE_FOR_XML = cfg.SAFE_FOR_XML !== false;
      WHOLE_DOCUMENT = cfg.WHOLE_DOCUMENT || false;
      RETURN_DOM = cfg.RETURN_DOM || false;
      RETURN_DOM_FRAGMENT = cfg.RETURN_DOM_FRAGMENT || false;
      RETURN_TRUSTED_TYPE = cfg.RETURN_TRUSTED_TYPE || false;
      FORCE_BODY = cfg.FORCE_BODY || false;
      SANITIZE_DOM = cfg.SANITIZE_DOM !== false;
      SANITIZE_NAMED_PROPS = cfg.SANITIZE_NAMED_PROPS || false;
      KEEP_CONTENT = cfg.KEEP_CONTENT !== false;
      IN_PLACE = cfg.IN_PLACE || false;
      IS_ALLOWED_URI$1 = isRegex(cfg.ALLOWED_URI_REGEXP) ? cfg.ALLOWED_URI_REGEXP : IS_ALLOWED_URI;
      NAMESPACE = typeof cfg.NAMESPACE === "string" ? cfg.NAMESPACE : HTML_NAMESPACE;
      MATHML_TEXT_INTEGRATION_POINTS = _resolveObjectOption(cfg, "MATHML_TEXT_INTEGRATION_POINTS", DEFAULT_MATHML_TEXT_INTEGRATION_POINTS);
      HTML_INTEGRATION_POINTS = _resolveObjectOption(cfg, "HTML_INTEGRATION_POINTS", DEFAULT_HTML_INTEGRATION_POINTS);
      const customElementHandling = _resolveObjectOption(cfg, "CUSTOM_ELEMENT_HANDLING", DEFAULT_CUSTOM_ELEMENT_HANDLING);
      CUSTOM_ELEMENT_HANDLING = create(null);
      if (objectHasOwnProperty(customElementHandling, "tagNameCheck") && isRegexOrFunction(customElementHandling.tagNameCheck)) CUSTOM_ELEMENT_HANDLING.tagNameCheck = customElementHandling.tagNameCheck;
      if (objectHasOwnProperty(customElementHandling, "attributeNameCheck") && isRegexOrFunction(customElementHandling.attributeNameCheck)) CUSTOM_ELEMENT_HANDLING.attributeNameCheck = customElementHandling.attributeNameCheck;
      if (objectHasOwnProperty(customElementHandling, "allowCustomizedBuiltInElements") && typeof customElementHandling.allowCustomizedBuiltInElements === "boolean") CUSTOM_ELEMENT_HANDLING.allowCustomizedBuiltInElements = customElementHandling.allowCustomizedBuiltInElements;
      seal(CUSTOM_ELEMENT_HANDLING);
      if (SAFE_FOR_TEMPLATES) ALLOW_DATA_ATTR = false;
      if (RETURN_DOM_FRAGMENT) RETURN_DOM = true;
      if (USE_PROFILES) {
        if ((objectHasOwnProperty(cfg, "ALLOWED_TAGS") || objectHasOwnProperty(cfg, "ALLOWED_ATTR")) && typeof console !== "undefined" && typeof console.warn === "function") console.warn("DOMPurify: USE_PROFILES overrides ALLOWED_TAGS and ALLOWED_ATTR. Do not use these options together.");
        ALLOWED_TAGS = addToSet({}, text5);
        ALLOWED_ATTR = create(null);
        if (USE_PROFILES.html === true) {
          addToSet(ALLOWED_TAGS, html$1);
          addToSet(ALLOWED_ATTR, html);
        }
        if (USE_PROFILES.svg === true) {
          addToSet(ALLOWED_TAGS, svg$1);
          addToSet(ALLOWED_ATTR, svg);
          addToSet(ALLOWED_ATTR, xml);
        }
        if (USE_PROFILES.svgFilters === true) {
          addToSet(ALLOWED_TAGS, svgFilters);
          addToSet(ALLOWED_ATTR, svg);
          addToSet(ALLOWED_ATTR, xml);
        }
        if (USE_PROFILES.mathMl === true) {
          addToSet(ALLOWED_TAGS, mathMl$1);
          addToSet(ALLOWED_ATTR, mathMl);
          addToSet(ALLOWED_ATTR, xml);
        }
      }
      EXTRA_ELEMENT_HANDLING.tagCheck = null;
      EXTRA_ELEMENT_HANDLING.attributeCheck = null;
      if (objectHasOwnProperty(cfg, "ADD_TAGS")) {
        if (typeof cfg.ADD_TAGS === "function") EXTRA_ELEMENT_HANDLING.tagCheck = cfg.ADD_TAGS;
        else if (arrayIsArray(cfg.ADD_TAGS)) {
          if (ALLOWED_TAGS === DEFAULT_ALLOWED_TAGS) ALLOWED_TAGS = cloneSet(ALLOWED_TAGS);
          addToSet(ALLOWED_TAGS, cfg.ADD_TAGS, transformCaseFunc);
        }
      }
      if (objectHasOwnProperty(cfg, "ADD_ATTR")) {
        if (typeof cfg.ADD_ATTR === "function") EXTRA_ELEMENT_HANDLING.attributeCheck = cfg.ADD_ATTR;
        else if (arrayIsArray(cfg.ADD_ATTR)) {
          if (ALLOWED_ATTR === DEFAULT_ALLOWED_ATTR) ALLOWED_ATTR = cloneSet(ALLOWED_ATTR);
          addToSet(ALLOWED_ATTR, cfg.ADD_ATTR, transformCaseFunc);
        }
      }
      if (objectHasOwnProperty(cfg, "ADD_FORBID_CONTENTS") && arrayIsArray(cfg.ADD_FORBID_CONTENTS)) {
        if (FORBID_CONTENTS === DEFAULT_FORBID_CONTENTS) FORBID_CONTENTS = cloneSet(FORBID_CONTENTS);
        addToSet(FORBID_CONTENTS, cfg.ADD_FORBID_CONTENTS, transformCaseFunc);
      }
      if (KEEP_CONTENT) ALLOWED_TAGS["#text"] = true;
      if (WHOLE_DOCUMENT) addToSet(ALLOWED_TAGS, [
        "html",
        "head",
        "body"
      ]);
      if (ALLOWED_TAGS.table) {
        ALLOWED_TAGS.tbody = true;
        delete FORBID_TAGS.tbody;
      }
      if (cfg.TRUSTED_TYPES_POLICY) {
        if (typeof cfg.TRUSTED_TYPES_POLICY.createHTML !== "function") throw typeErrorCreate('TRUSTED_TYPES_POLICY configuration option must provide a "createHTML" hook.');
        if (typeof cfg.TRUSTED_TYPES_POLICY.createScriptURL !== "function") throw typeErrorCreate('TRUSTED_TYPES_POLICY configuration option must provide a "createScriptURL" hook.');
        const previousTrustedTypesPolicy = trustedTypesPolicy;
        trustedTypesPolicy = cfg.TRUSTED_TYPES_POLICY;
        try {
          emptyHTML = _createTrustedHTML("");
        } catch (error) {
          trustedTypesPolicy = previousTrustedTypesPolicy;
          throw error;
        }
      } else if (cfg.TRUSTED_TYPES_POLICY === null) {
        trustedTypesPolicy = void 0;
        emptyHTML = "";
      } else {
        if (trustedTypesPolicy === void 0) trustedTypesPolicy = _getDefaultTrustedTypesPolicy();
        if (trustedTypesPolicy && typeof emptyHTML === "string") emptyHTML = _createTrustedHTML("");
      }
      CONFIG8 = freeze(cfg);
    };
    const ALL_SVG_TAGS = addToSet({}, [
      ...svg$1,
      ...svgFilters,
      ...svgDisallowed
    ]);
    const ALL_MATHML_TAGS = addToSet({}, [...mathMl$1, ...mathMlDisallowed]);
    const _checkSvgNamespace = function _checkSvgNamespace2(tagName, parentNamespace, parentTagName) {
      if (parentNamespace === HTML_NAMESPACE) return tagName === "svg";
      if (parentNamespace === MATHML_NAMESPACE) return tagName === "svg" && (parentTagName === "annotation-xml" || MATHML_TEXT_INTEGRATION_POINTS[parentTagName]);
      return Boolean(ALL_SVG_TAGS[tagName]);
    };
    const _checkMathMlNamespace = function _checkMathMlNamespace2(tagName, parentNamespace, parentTagName) {
      if (parentNamespace === HTML_NAMESPACE) return tagName === "math";
      if (parentNamespace === SVG_NAMESPACE) return tagName === "math" && HTML_INTEGRATION_POINTS[parentTagName];
      return Boolean(ALL_MATHML_TAGS[tagName]);
    };
    const _checkHtmlNamespace = function _checkHtmlNamespace2(tagName, parentNamespace, parentTagName) {
      if (parentNamespace === SVG_NAMESPACE && !HTML_INTEGRATION_POINTS[parentTagName]) return false;
      if (parentNamespace === MATHML_NAMESPACE && !MATHML_TEXT_INTEGRATION_POINTS[parentTagName]) return false;
      return !ALL_MATHML_TAGS[tagName] && (COMMON_SVG_AND_HTML_ELEMENTS[tagName] || !ALL_SVG_TAGS[tagName]);
    };
    const _checkValidNamespace = function _checkValidNamespace2(element2) {
      const elementNamespace = _readNamespaceURI(element2);
      const tagName = stringToLowerCase(_readNodeName(element2));
      const parentNode = getParentNode(element2);
      let parentNamespace = NAMESPACE;
      let parentTagName = "template";
      if (parentNode && _readNodeType(parentNode) === NODE_TYPE.element) {
        parentNamespace = _readNamespaceURI(parentNode);
        parentTagName = stringToLowerCase(_readNodeName(parentNode));
      }
      if (!ALLOWED_NAMESPACES[elementNamespace]) return false;
      if (elementNamespace === SVG_NAMESPACE) return _checkSvgNamespace(tagName, parentNamespace, parentTagName);
      if (elementNamespace === MATHML_NAMESPACE) return _checkMathMlNamespace(tagName, parentNamespace, parentTagName);
      if (elementNamespace === HTML_NAMESPACE) return _checkHtmlNamespace(tagName, parentNamespace, parentTagName);
      return PARSER_MEDIA_TYPE === "application/xhtml+xml";
    };
    const _forceRemove = function _forceRemove2(node) {
      arrayPush(DOMPurify.removed, { element: node });
      try {
        getParentNode(node).removeChild(node);
      } catch (_2) {
        remove(node);
        if (!getParentNode(node)) throw typeErrorCreate("a node selected for removal could not be detached from its tree and cannot be safely returned; refusing to sanitize in place");
      }
    };
    const _stripAttributeNode = function _stripAttributeNode2(element2, attribute, name) {
      try {
        removeAttributeNode(element2, attribute);
      } catch (_2) {
        try {
          element2.removeAttribute(name);
        } catch (_3) {
        }
      }
    };
    const _neutralizeRoot = function _neutralizeRoot2(root) {
      _neutralizeSubtree(root);
      const childNodes = getChildNodes(root);
      if (childNodes) arrayForEach(arraySlice(childNodes), (child) => {
        try {
          remove(child);
        } catch (_2) {
        }
      });
      if (_readNodeType(root) === NODE_TYPE.element) _stripAttributes(root, false);
    };
    const _removeAttribute = function _removeAttribute2(name, element2, attr) {
      if (!attr) try {
        attr = element2.getAttributeNode(name);
      } catch (_2) {
        attr = null;
      }
      arrayPush(DOMPurify.removed, {
        attribute: attr || null,
        from: element2
      });
      if (attr) _stripAttributeNode(element2, attr, name);
      else try {
        element2.removeAttribute(name);
      } catch (_2) {
      }
      if (name === "is") {
        if (RETURN_DOM || RETURN_DOM_FRAGMENT) try {
          _forceRemove(element2);
        } catch (_2) {
        }
        else try {
          element2.setAttribute(name, "");
        } catch (_2) {
        }
      }
    };
    const _stripAttributes = function _stripAttributes2(element2, keepAllowed) {
      const attributes = getAttributes(element2);
      if (!attributes) return;
      for (let i = attributes.length - 1; i >= 0; --i) {
        const attribute = attributes[i];
        const name = attribute && attribute.name;
        if (typeof name === "string" && !(keepAllowed && ALLOWED_ATTR[transformCaseFunc(name)])) _stripAttributeNode(element2, attribute, name);
      }
    };
    const _walkTree = function _walkTree2(root, visit) {
      let intoShadow = arguments.length > 2 && arguments[2] !== void 0 ? arguments[2] : false;
      const stack = [root];
      while (stack.length > 0) {
        const node = stack.pop();
        if (visit(node) === false) continue;
        if (intoShadow && _readNodeType(node) === NODE_TYPE.element) {
          const shadowRoot = getShadowRoot(node);
          if (_isDocumentFragment(shadowRoot)) stack.push(shadowRoot);
        }
        const childNodes = getChildNodes(node);
        if (childNodes) for (let i = childNodes.length - 1; i >= 0; --i) stack.push(childNodes[i]);
      }
    };
    const _neutralizeSubtree = function _neutralizeSubtree2(root) {
      _walkTree(root, (node) => {
        if (_readNodeType(node) === NODE_TYPE.element) _stripAttributes(node, true);
      });
    };
    const _collectLiveNodes = function _collectLiveNodes2(root) {
      const nodes = [];
      _walkTree(root, (node) => {
        nodes.push(node);
      }, true);
      return nodes;
    };
    const _neutralizeEscapedElements = function _neutralizeEscapedElements2(root, before) {
      const reachable = setCreate();
      arrayForEach(_collectLiveNodes(root), (node) => {
        if (_readNodeType(node) === NODE_TYPE.element) setAdd(reachable, node);
      });
      arrayForEach(before, (node) => {
        if (_readNodeType(node) === NODE_TYPE.element && !setHas(reachable, node)) _stripAttributes(node, true);
      });
    };
    const _neutralizeDiscarded = function _neutralizeDiscarded2(root, before) {
      let rootRemoved = false;
      arrayForEach(DOMPurify.removed, (entry) => {
        if (entry.element) {
          rootRemoved = rootRemoved || entry.element === root;
          _neutralizeSubtree(entry.element);
        }
      });
      _neutralizeEscapedElements(root, before);
      return rootRemoved;
    };
    const MAX_UNVISITED_ROUNDS = 8;
    const _sanitizeUnvisitedNodes = function _sanitizeUnvisitedNodes2(root, before) {
      const visited = IN_PLACE_VISITED;
      let original = null;
      const getOriginal = () => {
        if (!original) {
          original = setCreate();
          arrayForEach(before, (beforeNode) => {
            setAdd(original, beforeNode);
          });
        }
        return original;
      };
      for (let round = 0; ; round++) {
        const live2 = _collectLiveNodes(root);
        const containers = [root];
        let pending2 = false;
        arrayForEach(live2, (node) => {
          if (_readNodeType(node) === NODE_TYPE.documentFragment) arrayPush(containers, node);
          else if (!pending2 && !setHas(visited, node)) pending2 = setHas(getOriginal(), node);
        });
        if (!pending2) return;
        if (round >= MAX_UNVISITED_ROUNDS) throw typeErrorCreate("the tree kept changing during in-place sanitization; refusing to return it");
        arrayForEach(containers, (container, index) => {
          _sanitizeUnvisitedIn(container, index > 0, root, getOriginal());
        });
      }
    };
    const _sanitizeUnvisitedIn = function _sanitizeUnvisitedIn2(container, inShadow, root, original) {
      const iterator = _createNodeIterator(container);
      let node;
      while (node = iterator.nextNode()) {
        if (!setHas(original, node) || setHas(IN_PLACE_VISITED, node)) continue;
        if (inShadow) _executeHooks(hooks.uponSanitizeShadowNode, node, null);
        _sanitizeNode(node, root);
      }
    };
    const _markVisited = function _markVisited2(node) {
      if (IN_PLACE_VISITED) setAdd(IN_PLACE_VISITED, node);
    };
    const _isPatchLinkageAttribute = function _isPatchLinkageAttribute2(lcName, lcTag) {
      if (!SAFE_FOR_XML) return false;
      if (lcName === "patchsrc") return true;
      return lcName === "for" && lcTag !== "label" && lcTag !== "output";
    };
    const _neutralizePatchLinkage = function _neutralizePatchLinkage2(root) {
      if (!SAFE_FOR_XML) return;
      _walkTree(root, (node) => {
        const nodeType = _readNodeType(node);
        if (nodeType === NODE_TYPE.processingInstruction || nodeType === NODE_TYPE.comment && regExpTest(COMMENT_MARKUP_PROBE, node.data)) {
          try {
            remove(node);
          } catch (_2) {
          }
          return false;
        }
        if (nodeType === NODE_TYPE.element) {
          const element2 = node;
          const lcTag = transformCaseFunc(_readNodeName(node));
          try {
            if (element2.hasAttribute && element2.hasAttribute("patchsrc")) element2.removeAttribute("patchsrc");
            if (element2.hasAttribute && element2.hasAttribute("for") && _isPatchLinkageAttribute("for", lcTag)) element2.removeAttribute("for");
          } catch (_2) {
          }
        }
        return true;
      });
    };
    const _initDocument = function _initDocument2(dirty) {
      let doc = null;
      let leadingWhitespace = null;
      if (FORCE_BODY) dirty = "<remove></remove>" + dirty;
      else {
        const matches2 = stringMatch(dirty, LEADING_WHITESPACE);
        leadingWhitespace = matches2 && matches2[0];
      }
      if (PARSER_MEDIA_TYPE === "application/xhtml+xml" && NAMESPACE === HTML_NAMESPACE) dirty = '<html xmlns="http://www.w3.org/1999/xhtml"><head></head><body>' + dirty + "</body></html>";
      const dirtyPayload = trustedTypesPolicy ? _createTrustedHTML(dirty) : dirty;
      if (NAMESPACE === HTML_NAMESPACE) try {
        doc = new DOMParser().parseFromString(dirtyPayload, PARSER_MEDIA_TYPE);
      } catch (_2) {
      }
      if (!doc || !doc.documentElement) {
        doc = implementation.createDocument(NAMESPACE, "template", null);
        try {
          doc.documentElement.innerHTML = IS_EMPTY_INPUT ? emptyHTML : dirtyPayload;
        } catch (_2) {
        }
      }
      const body = doc.body || doc.documentElement;
      if (dirty && leadingWhitespace) body.insertBefore(document2.createTextNode(leadingWhitespace), body.childNodes[0] || null);
      if (NAMESPACE === HTML_NAMESPACE) return getElementsByTagName.call(doc, WHOLE_DOCUMENT ? "html" : "body")[0];
      return WHOLE_DOCUMENT ? doc.documentElement : body;
    };
    const _createNodeIterator = function _createNodeIterator2(root) {
      let characterDataOnly = arguments.length > 1 && arguments[1] !== void 0 ? arguments[1] : false;
      const doc = getOwnerDocument ? getOwnerDocument(root) : root.ownerDocument;
      return createNodeIterator.call(doc || root, root, (characterDataOnly ? 0 : NodeFilter.SHOW_ELEMENT) | NodeFilter.SHOW_COMMENT | NodeFilter.SHOW_TEXT | NodeFilter.SHOW_PROCESSING_INSTRUCTION | NodeFilter.SHOW_CDATA_SECTION, null);
    };
    const _stripTemplateExpressions = function _stripTemplateExpressions2(value) {
      value = stringReplace(value, MUSTACHE_EXPR$1, " ");
      value = stringReplace(value, ERB_EXPR$1, " ");
      value = stringReplace(value, TMPLIT_EXPR$1, " ");
      return value;
    };
    const _scrubTemplateExpressions2 = function _scrubTemplateExpressions(node) {
      var _node$querySelectorAl;
      _scrubOwnCharacterData(node);
      const templates = (_node$querySelectorAl = node.querySelectorAll) === null || _node$querySelectorAl === void 0 ? void 0 : _node$querySelectorAl.call(node, "template");
      if (templates) arrayForEach(templates, (tmpl) => {
        if (_isDocumentFragment(tmpl.content)) _scrubTemplateExpressions2(tmpl.content);
      });
    };
    const _scrubOwnCharacterData = function _scrubOwnCharacterData2(node) {
      node.normalize();
      const walker = _createNodeIterator(node, true);
      let currentNode = walker.nextNode();
      while (currentNode) {
        currentNode.data = _stripTemplateExpressions(currentNode.data);
        currentNode = walker.nextNode();
      }
    };
    const _isClobbered = function _isClobbered2(element2) {
      const realTagName = getNodeName ? getNodeName(element2) : null;
      if (typeof realTagName !== "string") return false;
      if (transformCaseFunc(realTagName) !== "form") return false;
      return typeof element2.nodeName !== "string" || typeof element2.textContent !== "string" || typeof element2.removeChild !== "function" || element2.attributes !== getAttributes(element2) || typeof element2.removeAttribute !== "function" || typeof element2.removeAttributeNode !== "function" || typeof element2.getAttributeNode !== "function" || typeof element2.setAttribute !== "function" || typeof element2.namespaceURI !== "string" || typeof element2.insertBefore !== "function" || typeof element2.hasChildNodes !== "function" || element2.nodeType !== getNodeType(element2) || element2.childNodes !== getChildNodes(element2);
    };
    const _nodeTypeOf = function _nodeTypeOf2(value) {
      if (!getNodeType || typeof value !== "object" || value === null) return null;
      try {
        const nodeType = getNodeType(value);
        return typeof nodeType === "number" ? nodeType : null;
      } catch (_2) {
        return null;
      }
    };
    const _isDocumentFragment = function _isDocumentFragment2(value) {
      return _nodeTypeOf(value) === NODE_TYPE.documentFragment;
    };
    const _isNode = function _isNode2(value) {
      return _nodeTypeOf(value) !== null;
    };
    function _executeHooks(hooks2, currentNode, data) {
      if (hooks2.length === 0) return;
      arrayForEach(hooks2, (hook) => {
        hook.call(DOMPurify, currentNode, data, CONFIG8);
      });
    }
    const _isUnsafeNode = function _isUnsafeNode2(currentNode, tagName, nodeType) {
      if (SAFE_FOR_XML && nodeType === NODE_TYPE.element && currentNode.hasChildNodes() && !_isNode(currentNode.firstElementChild) && regExpTest(ELEMENT_MARKUP_PROBE, currentNode.textContent) && regExpTest(ELEMENT_MARKUP_PROBE, currentNode.innerHTML)) return true;
      if (SAFE_FOR_XML && LITERAL_TEXT_ELEMENTS[tagName] && nodeType === NODE_TYPE.element && _readNamespaceURI(currentNode) === HTML_NAMESPACE && (_isNode(currentNode.firstElementChild) || typeof currentNode.textContent === "string" && regExpTest(ELEMENT_MARKUP_PROBE, currentNode.textContent))) return true;
      if (nodeType === NODE_TYPE.processingInstruction) return true;
      if (SAFE_FOR_XML && nodeType === NODE_TYPE.comment && regExpTest(COMMENT_MARKUP_PROBE, currentNode.data)) return true;
      return false;
    };
    const _matchesNameCheck = function _matchesNameCheck2(check, name) {
      if (check instanceof RegExp) return regExpTest(check, name);
      if (check instanceof Function) {
        for (var _len = arguments.length, args = new Array(_len > 2 ? _len - 2 : 0), _key = 2; _key < _len; _key++) args[_key - 2] = arguments[_key];
        return Boolean(check(name, ...args));
      }
      return false;
    };
    const _sanitizeDisallowedNode = function _sanitizeDisallowedNode2(currentNode, tagName, root) {
      if (!FORBID_TAGS[tagName] && _isBasicCustomElement(tagName) && _matchesNameCheck(CUSTOM_ELEMENT_HANDLING.tagNameCheck, tagName)) return false;
      if (KEEP_CONTENT && !FORBID_CONTENTS[tagName] && !FORBID_CONTENTS[stringToLowerCase(tagName)]) {
        const parentNode = getParentNode(currentNode);
        const childNodes = getChildNodes(currentNode);
        if (childNodes && parentNode) {
          const childCount = childNodes.length;
          for (let i = childCount - 1; i >= 0; --i) {
            const hoisted = currentNode === root ? cloneNode(childNodes[i], true) : childNodes[i];
            parentNode.insertBefore(hoisted, getNextSibling(currentNode));
          }
        }
      }
      _forceRemove(currentNode);
      return true;
    };
    const _forkSharedAllowlist = function _forkSharedAllowlist2(hookList, set, defaultSet, setConfigSet) {
      if (hookList.length === 0) return set;
      return set === defaultSet || set === setConfigSet ? cloneSet(set) : set;
    };
    const _handleHookDetachedNode = function _handleHookDetachedNode2(currentNode, root) {
      if (currentNode === root || getParentNode(currentNode) !== null) return false;
      if (IN_PLACE) _neutralizeSubtree(currentNode);
      return true;
    };
    const _sanitizeElements = function _sanitizeElements2(currentNode, root) {
      _markVisited(currentNode);
      _executeHooks(hooks.beforeSanitizeElements, currentNode, null);
      if (_handleHookDetachedNode(currentNode, root)) return true;
      if (_isClobbered(currentNode)) {
        _forceRemove(currentNode);
        return true;
      }
      const tagName = transformCaseFunc(_readNodeName(currentNode));
      const nodeType = _readNodeType(currentNode);
      ALLOWED_TAGS = _forkSharedAllowlist(hooks.uponSanitizeElement, ALLOWED_TAGS, DEFAULT_ALLOWED_TAGS, SET_CONFIG_ALLOWED_TAGS);
      _executeHooks(hooks.uponSanitizeElement, currentNode, {
        tagName,
        allowedTags: ALLOWED_TAGS
      });
      if (_handleHookDetachedNode(currentNode, root)) return true;
      if (_isUnsafeNode(currentNode, tagName, nodeType)) {
        _forceRemove(currentNode);
        return true;
      }
      if (FORBID_TAGS[tagName] || !(EXTRA_ELEMENT_HANDLING.tagCheck instanceof Function && EXTRA_ELEMENT_HANDLING.tagCheck(tagName)) && !ALLOWED_TAGS[tagName]) {
        const removed = _sanitizeDisallowedNode(currentNode, tagName, root);
        if (removed === false) {
          _executeHooks(hooks.afterSanitizeElements, currentNode, null);
          if (_handleHookDetachedNode(currentNode, root)) return true;
        }
        return removed;
      }
      if (nodeType === NODE_TYPE.element && !_checkValidNamespace(currentNode)) {
        _forceRemove(currentNode);
        return true;
      }
      if ((tagName === "noscript" || tagName === "noembed" || tagName === "noframes") && regExpTest(FALLBACK_TAG_CLOSE, currentNode.innerHTML)) {
        _forceRemove(currentNode);
        return true;
      }
      if (SAFE_FOR_TEMPLATES && nodeType === NODE_TYPE.text) {
        const text8 = currentNode.textContent;
        const content = _stripTemplateExpressions(text8);
        if (text8 !== content) {
          arrayPush(DOMPurify.removed, { element: currentNode.cloneNode() });
          currentNode.textContent = content;
        }
      }
      _executeHooks(hooks.afterSanitizeElements, currentNode, null);
      return _handleHookDetachedNode(currentNode, root);
    };
    const _isValidAttribute = function _isValidAttribute2(lcTag, lcName, value) {
      if (FORBID_ATTR[lcName]) return false;
      if (_isPatchLinkageAttribute(lcName, lcTag)) return false;
      if (SANITIZE_DOM && (lcName === "id" || lcName === "name") && (value in document2 || value in formElement)) return false;
      const nameIsPermitted = ALLOWED_ATTR[lcName] || EXTRA_ELEMENT_HANDLING.attributeCheck instanceof Function && EXTRA_ELEMENT_HANDLING.attributeCheck(lcName, lcTag);
      if (ALLOW_DATA_ATTR && regExpTest(DATA_ATTR$1, lcName)) return true;
      if (ALLOW_ARIA_ATTR && regExpTest(ARIA_ATTR$1, lcName)) return true;
      if (!nameIsPermitted) return _isBasicCustomElement(lcTag) && _matchesNameCheck(CUSTOM_ELEMENT_HANDLING.tagNameCheck, lcTag) && _matchesNameCheck(CUSTOM_ELEMENT_HANDLING.attributeNameCheck, lcName, lcTag) || lcName === "is" && CUSTOM_ELEMENT_HANDLING.allowCustomizedBuiltInElements && _matchesNameCheck(CUSTOM_ELEMENT_HANDLING.tagNameCheck, value);
      if (URI_SAFE_ATTRIBUTES[lcName]) return true;
      const compactValue = stringReplace(value, ATTR_WHITESPACE$1, "");
      if (regExpTest(IS_ALLOWED_URI$1, compactValue)) return true;
      if ((lcName === "src" || lcName === "xlink:href" || lcName === "href") && lcTag !== "script" && stringIndexOf(value, "data:") === 0 && DATA_URI_TAGS[lcTag]) return true;
      if (ALLOW_UNKNOWN_PROTOCOLS && !regExpTest(IS_SCRIPT_OR_DATA$1, compactValue)) return true;
      return !value;
    };
    const RESERVED_CUSTOM_ELEMENT_NAMES = addToSet({}, [
      "annotation-xml",
      "color-profile",
      "font-face",
      "font-face-format",
      "font-face-name",
      "font-face-src",
      "font-face-uri",
      "missing-glyph"
    ]);
    const _isBasicCustomElement = function _isBasicCustomElement2(tagName) {
      return !RESERVED_CUSTOM_ELEMENT_NAMES[stringToLowerCase(tagName)] && regExpTest(CUSTOM_ELEMENT$1, tagName);
    };
    const _applyTrustedTypesToAttribute = function _applyTrustedTypesToAttribute2(lcTag, lcName, namespaceURI, value) {
      if (trustedTypesPolicy && typeof trustedTypes === "object" && typeof trustedTypes.getAttributeType === "function" && !namespaceURI) switch (trustedTypes.getAttributeType(lcTag, lcName)) {
        case "TrustedHTML":
          return _createTrustedHTML(value);
        case "TrustedScriptURL":
          return _createTrustedScriptURL(value);
      }
      return value;
    };
    const _setAttributeValue = function _setAttributeValue2(currentNode, name, namespaceURI, value) {
      try {
        if (namespaceURI) currentNode.setAttributeNS(namespaceURI, name, value);
        else currentNode.setAttribute(name, value);
        if (_isClobbered(currentNode)) {
          _forceRemove(currentNode);
          return false;
        }
        return true;
      } catch (_2) {
        _removeAttribute(name, currentNode);
        return false;
      }
    };
    const _isUnsafeAttributeValue = function _isUnsafeAttributeValue2(name, value) {
      if (SAFE_FOR_XML && regExpTest(ATTR_VALUE_BREAKOUT, value)) return true;
      return stringToLowerCase(name) === "attributename" && stringIndexOf(value, "href") !== -1;
    };
    const _sanitizeAttributes = function _sanitizeAttributes2(currentNode, root) {
      _executeHooks(hooks.beforeSanitizeAttributes, currentNode, null);
      if (_handleHookDetachedNode(currentNode, root)) return;
      const attributes = currentNode.attributes;
      if (!attributes || _isClobbered(currentNode)) return;
      ALLOWED_ATTR = _forkSharedAllowlist(hooks.uponSanitizeAttribute, ALLOWED_ATTR, DEFAULT_ALLOWED_ATTR, SET_CONFIG_ALLOWED_ATTR);
      const hookEvent = {
        attrName: "",
        attrValue: "",
        keepAttr: true,
        allowedAttributes: ALLOWED_ATTR,
        forceKeepAttr: void 0
      };
      let l3 = attributes.length;
      const lcTag = transformCaseFunc(_readNodeName(currentNode));
      while (l3--) {
        const attr = attributes[l3];
        const name = attr.name, namespaceURI = attr.namespaceURI, attrValue = attr.value;
        const lcName = transformCaseFunc(name);
        const initValue = attrValue;
        let value = name === "value" ? initValue : stringTrim(initValue);
        let recreatedNamedProp = false;
        hookEvent.attrName = lcName;
        hookEvent.attrValue = value;
        hookEvent.keepAttr = true;
        hookEvent.forceKeepAttr = void 0;
        _executeHooks(hooks.uponSanitizeAttribute, currentNode, hookEvent);
        value = hookEvent.attrValue;
        if (SANITIZE_NAMED_PROPS && (lcName === "id" || lcName === "name") && stringIndexOf(value, SANITIZE_NAMED_PROPS_PREFIX) !== 0) {
          _removeAttribute(name, currentNode, attr);
          value = SANITIZE_NAMED_PROPS_PREFIX + value;
          recreatedNamedProp = true;
        }
        if (_isUnsafeAttributeValue(name, value)) {
          _removeAttribute(name, currentNode, attr);
          continue;
        }
        if (hookEvent.forceKeepAttr) continue;
        if (!hookEvent.keepAttr) {
          _removeAttribute(name, currentNode, attr);
          continue;
        }
        if (!ALLOW_SELF_CLOSE_IN_ATTR && regExpTest(SELF_CLOSING_TAG, value)) {
          _removeAttribute(name, currentNode, attr);
          continue;
        }
        if (SAFE_FOR_TEMPLATES) value = _stripTemplateExpressions(value);
        if (!_isValidAttribute(lcTag, lcName, value)) {
          _removeAttribute(name, currentNode, attr);
          continue;
        }
        value = _applyTrustedTypesToAttribute(lcTag, lcName, namespaceURI, value);
        if (value !== initValue) {
          if (_setAttributeValue(currentNode, name, namespaceURI, value) && recreatedNamedProp) arrayPop(DOMPurify.removed);
        }
      }
      _executeHooks(hooks.afterSanitizeAttributes, currentNode, null);
      _handleHookDetachedNode(currentNode, root);
    };
    const _sanitizeNode = function _sanitizeNode2(node, root) {
      _sanitizeElements(node, root);
      _sanitizeAttributes(node, root);
      if (_isDocumentFragment(node.content)) _sanitizeShadowDOM2(node.content);
    };
    const _sanitizeShadowDOM2 = function _sanitizeShadowDOM(fragment) {
      let shadowNode = null;
      const shadowIterator = _createNodeIterator(fragment);
      _executeHooks(hooks.beforeSanitizeShadowDOM, fragment, null);
      while (shadowNode = shadowIterator.nextNode()) {
        _executeHooks(hooks.uponSanitizeShadowNode, shadowNode, null);
        _sanitizeNode(shadowNode, fragment);
        if (_readNodeType(shadowNode) === NODE_TYPE.element) {
          const innerSr = getShadowRoot(shadowNode);
          if (_isDocumentFragment(innerSr)) {
            _sanitizeAttachedShadowRoots(innerSr);
            _sanitizeShadowDOM2(innerSr);
          }
        }
      }
      if (SAFE_FOR_TEMPLATES) _scrubOwnCharacterData(fragment);
      _executeHooks(hooks.afterSanitizeShadowDOM, fragment, null);
    };
    const _sanitizeAttachedShadowRoots = function _sanitizeAttachedShadowRoots2(root) {
      const stack = [{
        node: root,
        shadow: null
      }];
      while (stack.length > 0) {
        const item2 = stack.pop();
        if (item2.shadow) {
          _sanitizeShadowDOM2(item2.shadow);
          continue;
        }
        const node = item2.node;
        const isElement = _readNodeType(node) === NODE_TYPE.element;
        const childNodes = getChildNodes(node);
        if (childNodes) for (let i = childNodes.length - 1; i >= 0; --i) stack.push({
          node: childNodes[i],
          shadow: null
        });
        if (isElement) {
          const rootName = getNodeName ? getNodeName(node) : null;
          if (typeof rootName === "string" && transformCaseFunc(rootName) === "template") {
            const content = node.content;
            if (_isDocumentFragment(content)) stack.push({
              node: content,
              shadow: null
            });
          }
        }
        if (isElement) {
          const sr = getShadowRoot(node);
          if (_isDocumentFragment(sr)) stack.push({
            node: null,
            shadow: sr
          }, {
            node: sr,
            shadow: null
          });
        }
      }
    };
    DOMPurify.sanitize = function(dirty) {
      let cfg = arguments.length > 1 && arguments[1] !== void 0 ? arguments[1] : {};
      let body = null;
      let importedNode = null;
      let currentNode = null;
      let returnNode = null;
      IS_EMPTY_INPUT = !dirty;
      if (IS_EMPTY_INPUT) dirty = "<!-->";
      if (typeof dirty !== "string" && !_isNode(dirty)) {
        dirty = stringifyValue(dirty);
        if (typeof dirty !== "string") throw typeErrorCreate("dirty is not a string, aborting");
      }
      if (!DOMPurify.isSupported) return dirty;
      if (SET_CONFIG) {
        ALLOWED_TAGS = SET_CONFIG_ALLOWED_TAGS;
        ALLOWED_ATTR = SET_CONFIG_ALLOWED_ATTR;
      } else _parseConfig(cfg);
      DOMPurify.removed = [];
      const inPlace = IN_PLACE && typeof dirty !== "string" && _isNode(dirty);
      let inPlaceNodes = [];
      const outerVisited = IN_PLACE_VISITED;
      if (inPlace) {
        _neutralizePatchLinkage(dirty);
        const nn = _readNodeName(dirty);
        if (typeof nn === "string") {
          const tagName = transformCaseFunc(nn);
          if (!ALLOWED_TAGS[tagName] || FORBID_TAGS[tagName]) {
            _neutralizeRoot(dirty);
            throw typeErrorCreate("root node is forbidden and cannot be sanitized in-place");
          }
        }
        if (_isClobbered(dirty)) {
          _neutralizeRoot(dirty);
          throw typeErrorCreate("root node is clobbered and cannot be sanitized in-place");
        }
        inPlaceNodes = _collectLiveNodes(dirty);
        IN_PLACE_VISITED = setCreate();
      } else if (_isNode(dirty)) {
        body = _initDocument("<!---->");
        importedNode = body.ownerDocument.importNode(dirty, true);
        if (importedNode.nodeType === NODE_TYPE.element && importedNode.nodeName === "BODY") body = importedNode;
        else if (importedNode.nodeName === "HTML") body = importedNode;
        else body.appendChild(importedNode);
        _sanitizeAttachedShadowRoots(body);
      } else {
        if (!RETURN_DOM && !SAFE_FOR_TEMPLATES && !WHOLE_DOCUMENT && dirty.indexOf("<") === -1) return _signOutput(dirty);
        body = _initDocument(dirty);
        if (!body) return RETURN_DOM ? null : RETURN_TRUSTED_TYPE ? emptyHTML : "";
      }
      if (body && FORCE_BODY) _forceRemove(body.firstChild);
      const walkRoot = inPlace ? dirty : body;
      try {
        if (inPlace) _sanitizeAttachedShadowRoots(dirty);
        const nodeIterator = _createNodeIterator(walkRoot);
        while (currentNode = nodeIterator.nextNode()) _sanitizeNode(currentNode, walkRoot);
        if (inPlace) _sanitizeUnvisitedNodes(dirty, inPlaceNodes);
      } catch (error) {
        if (inPlace) {
          _neutralizeRoot(dirty);
          _neutralizeDiscarded(dirty, inPlaceNodes);
        }
        throw error;
      } finally {
        IN_PLACE_VISITED = outerVisited;
      }
      if (inPlace) {
        if (_neutralizeDiscarded(dirty, inPlaceNodes)) throw typeErrorCreate("a node selected for removal could not be safely returned; refusing to sanitize in place");
        if (SAFE_FOR_TEMPLATES) _scrubTemplateExpressions2(dirty);
        return dirty;
      }
      if (RETURN_DOM) {
        if (SAFE_FOR_TEMPLATES) _scrubTemplateExpressions2(body);
        if (RETURN_DOM_FRAGMENT) {
          returnNode = createDocumentFragment.call(body.ownerDocument);
          while (body.firstChild) returnNode.appendChild(body.firstChild);
        } else returnNode = body;
        if (ALLOWED_ATTR.shadowroot || ALLOWED_ATTR.shadowrootmode) returnNode = importNode.call(originalDocument, returnNode, true);
        return returnNode;
      }
      const serialize = () => WHOLE_DOCUMENT ? body.outerHTML : body.innerHTML;
      let serializedHTML = serialize();
      if (SAFE_FOR_TEMPLATES && regExpTest(TMPL_MARKER_SERIALIZED, serializedHTML)) {
        _scrubOwnCharacterData(body);
        serializedHTML = serialize();
      }
      if (WHOLE_DOCUMENT && ALLOWED_TAGS["!doctype"] && body.ownerDocument && body.ownerDocument.doctype && body.ownerDocument.doctype.name && regExpTest(DOCTYPE_NAME, body.ownerDocument.doctype.name)) serializedHTML = "<!DOCTYPE " + body.ownerDocument.doctype.name + ">\n" + serializedHTML;
      return _signOutput(serializedHTML);
    };
    DOMPurify.setConfig = function() {
      let cfg = arguments.length > 0 && arguments[0] !== void 0 ? arguments[0] : {};
      _parseConfig(cfg);
      SET_CONFIG = true;
      SET_CONFIG_ALLOWED_TAGS = ALLOWED_TAGS;
      SET_CONFIG_ALLOWED_ATTR = ALLOWED_ATTR;
    };
    DOMPurify.clearConfig = function() {
      CONFIG8 = null;
      SET_CONFIG = false;
      SET_CONFIG_ALLOWED_TAGS = null;
      SET_CONFIG_ALLOWED_ATTR = null;
      trustedTypesPolicy = defaultTrustedTypesPolicy;
      emptyHTML = "";
    };
    DOMPurify.isValidAttribute = function(tag, attr, value) {
      if (!CONFIG8) _parseConfig({});
      const lcTag = transformCaseFunc(tag);
      const lcName = transformCaseFunc(attr);
      if (typeof value === "string" && (_isUnsafeAttributeValue(attr, value) || !ALLOW_SELF_CLOSE_IN_ATTR && regExpTest(SELF_CLOSING_TAG, value))) return false;
      return _isValidAttribute(lcTag, lcName, value);
    };
    DOMPurify.addHook = function(entryPoint, hookFunction) {
      if (typeof hookFunction !== "function") return;
      if (!objectHasOwnProperty(hooks, entryPoint)) return;
      arrayPush(hooks[entryPoint], hookFunction);
    };
    DOMPurify.removeHook = function(entryPoint, hookFunction) {
      if (!objectHasOwnProperty(hooks, entryPoint)) return;
      if (hookFunction !== void 0) {
        const index = arrayLastIndexOf(hooks[entryPoint], hookFunction);
        return index === -1 ? void 0 : arraySplice(hooks[entryPoint], index, 1)[0];
      }
      return arrayPop(hooks[entryPoint]);
    };
    DOMPurify.removeHooks = function(entryPoint) {
      if (!objectHasOwnProperty(hooks, entryPoint)) return;
      hooks[entryPoint] = [];
    };
    DOMPurify.removeAllHooks = function() {
      hooks = _createHooksMap();
    };
    return DOMPurify;
  }
  var purify_default = createDOMPurify();

  // node_modules/marked/lib/marked.esm.js
  function G() {
    return { async: false, breaks: false, extensions: null, gfm: true, hooks: null, pedantic: false, renderer: null, silent: false, tokenizer: null, walkTokens: null };
  }
  var S = G();
  function ue(l3) {
    S = l3;
  }
  var q = { exec: () => null };
  function D(l3) {
    let e = [];
    return (t) => {
      let n = Math.max(0, Math.min(3, t - 1)), r = e[n];
      return r || (r = l3(n), e[n] = r), r;
    };
  }
  function g(l3, e = "") {
    let t = typeof l3 == "string" ? l3 : l3.source, n = { replace: (r, s) => {
      let o = typeof s == "string" ? s : s.source;
      return o = o.replace(O.caret, "$1"), t = t.replace(r, o), n;
    }, getRegex: () => new RegExp(t, e) };
    return n;
  }
  var _e = ((l3 = "") => {
    try {
      return !!new RegExp("(?<=1)(?<!1)" + l3);
    } catch {
      return false;
    }
  })();
  var O = { codeRemoveIndent: /^(?: {0,3}\t| {1,4})/gm, listInterruptsParagraph: /^ {0,3}(?:[*+-]|1[.)])[ \t]+[^ \t\n]/, outputLinkReplace: /\\([\[\]])/g, indentCodeCompensation: /^(\s+)(?:```)/, beginningSpace: /^\s+/, endingHash: /#$/, startingSpaceChar: /^ /, endingSpaceChar: / $/, endingSpaceTabChar: /[ \t]$/, nonSpaceChar: /[^ ]/, newLineCharGlobal: /\n/g, tabCharGlobal: /\t/g, leadingSpaceTab: /^[ \t]+/, multipleSpaceGlobal: /\s+/g, blankLine: /^[ \t]*$/, doubleBlankLine: /\n[ \t]*\n[ \t]*$/, blockquoteStart: /^ {0,3}>/, blockquoteSetextReplace: /\n {0,3}((?:=+|-+)[ \t]*)(?=\n|$)/g, blockquoteSetextReplace2: /^ {0,3}>[ \t]?/gm, blockquoteMarkerWhitespace: /^( {0,3}>)(\t[ \t]*)/gm, nestedBlockMarker: /^ {0,3}(?:(?:[*+-]|\d{1,9}[.)])(?: |$)|> ?)/, listReplaceNesting: /^ {1,4}(?=( {4})*[^ ])/g, listIsTask: /^\[[ xX]\][ \t]+\S/, listReplaceTask: /^\[[ xX]\][ \t]+/, listTaskCheckbox: /\[[ xX]\]/, anyLine: /\n.*\n/, hrefBrackets: /^<(.*)>$/, tableDelimiter: /[:|]/, tableAlignChars: /^\||\| *$/g, tableRowBlankLine: /\n[ \t]*$/, tableAlignRight: /^ *-+: *$/, tableAlignCenter: /^ *:-+: *$/, tableAlignLeft: /^ *:-+ *$/, startATag: /^<a /i, endATag: /^<\/a>/i, startPreScriptTag: /^<(pre|code|kbd|script)(\s|>)/i, endPreScriptTag: /^<\/(pre|code|kbd|script)(\s|>)/i, startAngleBracket: /^</, endAngleBracket: />$/, pedanticHrefTitle: /^([^'"]*[^\s])\s+(['"])(.*)\2/, unicodeAlphaNumeric: /[\p{L}\p{N}]/u, numericCharacterReference: /&#(?:(\d{1,7})|[Xx]([A-Fa-f0-9]{1,6}));/, numericCharacterReferenceOrAmpersand: /&#(?:(\d{1,7})|[Xx]([A-Fa-f0-9]{1,6}));|&(?!(#\d{1,7}|#[Xx][a-fA-F0-9]{1,6}|\w+);)/g, escapeTest: /[&<>"']/, escapeReplace: /[&<>"']/g, escapeTestNoEncode: /[<>"']|&(?!(#\d{1,7}|#[Xx][a-fA-F0-9]{1,6}|\w+);)/, escapeReplaceNoEncode: /[<>"']|&(?!(#\d{1,7}|#[Xx][a-fA-F0-9]{1,6}|\w+);)/g, caret: /(^|[^\[])\^/g, percentDecode: /%25/g, findPipe: /\|/g, splitPipe: / \|/, slashPipe: /\\\|/g, carriageReturn: /\r\n|\r/g, spaceLine: /^ +$/gm, notSpaceStart: /^\S*/, endingNewline: /\n$/, listItemRegex: (l3) => new RegExp(`^( {0,3}${l3})((?:[	 ][^\\n]*)?(?:\\n|$))`), nextBulletRegex: D((l3) => new RegExp(`^ {0,${l3}}(?:[*+-]|\\d{1,9}[.)])((?:[ 	][^\\n]*)?(?:\\n|$))`)), hrRegex: D((l3) => new RegExp(`^ {0,${l3}}((?:-[ 	]*){3,}|(?:_[ 	]*){3,}|(?:\\*[ 	]*){3,})(?:\\n+|$)`)), fencesBeginRegex: D((l3) => new RegExp(`^ {0,${l3}}(?:\`\`\`|~~~)`)), headingBeginRegex: D((l3) => new RegExp(`^ {0,${l3}}#{1,6}(?:\\s|$)`)), pedanticHeadingBeginRegex: D((l3) => new RegExp(`^ {0,${l3}}#`)), htmlBeginRegex: D((l3) => new RegExp(`^ {0,${l3}}(?:</?(?:${he})(?:[ \\t]+|$|/?>)|<(?:(?:script|pre|style|textarea)(?:[\\s>]|$)|!--)|<\\?|<![A-Za-z]|<!\\[CDATA\\[)`, "i")), blockquoteBeginRegex: D((l3) => new RegExp(`^ {0,${l3}}>`)), nestedContainerMarkers: /^(?: {0,3}(?:(?:[*+-]|\d{1,9}[.)])[ \t]+|>[ \t]?))+/ };
  var Ge = /^(?:[ \t]*(?:\n|$))+/;
  var Ne = /^((?: {4}| {0,3}\t)[^\n]+(?:\n(?:[ \t]*(?:\n|$))*)?)+/;
  var Fe = /^ {0,3}(`{3,}(?=[^`\n]*(?:\n|$))|~{3,})([^\n]*)(?:\n|$)(?:|([\s\S]*?)(?:\n|$))(?: {0,3}(?:(?=`)\1`*|(?=~)\1~*) *(?=\n|$)|$)/;
  var V = /^ {0,3}((?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)/;
  var Qe = /^ {0,3}(#{1,6})(?=\s|$)(.*)(?:\n+|$)/;
  var ce = / {0,3}(?:[*+-]|\d{1,9}[.)])/;
  var he = "address|article|aside|base|basefont|blockquote|body|caption|center|col|colgroup|dd|details|dialog|dir|div|dl|dt|fieldset|figcaption|figure|footer|form|frame|frameset|h[1-6]|head|header|hr|html|iframe|legend|li|link|main|menu|menuitem|meta|nav|noframes|ol|optgroup|option|p|param|search|section|summary|table|tbody|td|tfoot|th|thead|title|tr|track|ul";
  var J = g(" {0,3}(?:</?(?:tag)(?:[ \\t]+|\\n|/?>)|<(?:(?:script|pre|style|textarea)(?:[\\s>]|$)|!--)|<\\?|<![A-Za-z]|<!\\[CDATA\\[)").replace("tag", he).getRegex();
  var $e = /^(?!bull |blockCode|fences|blockquote|heading|html|table)((?:.|\n(?!\s*?\n|bull |fences|blockquote|heading|hr|html|table))+?)\n {0,3}(=+|-+)[ \t]*(?:\n+|$)/;
  var Le = g($e).replace(/bull/g, ce).replace(/blockCode/g, /(?: {4}| {0,3}\t)/).replace(/fences/g, / {0,3}(?:`{3,}|~{3,})/).replace(/blockquote/g, / {0,3}>/).replace(/heading/g, / {0,3}#{1,6}(?:\s|$)/).replace(/hr/g, / {0,3}(?:(?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)/).replace(/\|table/g, "").replace(/html/g, J).getRegex();
  var We = g($e).replace(/bull/g, ce).replace(/blockCode/g, /(?: {4}| {0,3}\t)/).replace(/fences/g, / {0,3}(?:`{3,}|~{3,})/).replace(/blockquote/g, / {0,3}>/).replace(/heading/g, / {0,3}#{1,6}(?:\s|$)/).replace(/hr/g, / {0,3}(?:(?:-[\t ]*){3,}|(?:_[ \t]*){3,}|(?:\*[ \t]*){3,})(?:\n+|$)/).replace(/table/g, / {0,3}\|?(?:[:\- ]*\|)+[\:\- ]*\n/).replace(/html/g, J).getRegex();
  var de = /^([^\n]+(?:\n(?!hr|heading|lheading|blockquote|fences|list|html|table|[ \t]+\n)[^\n]+)*)/;
  var Ue = /^[^\n]+/;
  var ge = /(?!\s*\])(?:\\[\s\S]|[^\[\]\\\n]|\n(?![ \t]*\n))+/;
  var Ke = g(/^ {0,3}\[(label)\]: *(?:\n[ \t]*)?([^<\s][^\s]*|<(?:\\.|[^\n<>\\])*>)(?:(?: +(?:\n[ \t]*)?| *\n[ \t]*)(title))? *(?:\n+|$)/).replace("label", ge).replace("title", /(?:"(?:\\[\s\S]|[^"\\])*"|'(?:\\[\s\S]|[^'\\\n]|\n(?!\n))*'|\((?:\\[\s\S]|[^()\\])*\))/).getRegex();
  var Xe = g(/^(bull)([ \t][^\n]*?)?(?:\n|$)/).replace(/bull/g, ce).getRegex();
  var ke = /<!--(?:-?>|[\s\S]*?(?:-->|$))/;
  var Ve = g("^ {0,3}(?:<(script|pre|style|textarea)[\\s>][\\s\\S]*?(?:</\\1>[^\\n]*\\n*|$)|comment[^\\n]*(\\n+|$)|<\\?[\\s\\S]*?(?:\\?>[^\\n]*\\n*|$)|<![A-Z][\\s\\S]*?(?:>[^\\n]*\\n*|$)|<!\\[CDATA\\[[\\s\\S]*?(?:\\]\\]>[^\\n]*\\n*|$)|</?(tag)(?:[ \\t]+|\\n|/?>|$)[\\s\\S]*?(?:(?:\\n[ 	]*)+\\n|$)|<(?!(?:script|pre|style|textarea)(?![a-z0-9-]))([a-z][a-z0-9-]*)(?:attribute)*?[ \\t]*/?>(?=[ \\t]*(?:\\n|$))[\\s\\S]*?(?:(?:\\n[ 	]*)+\\n|$)|</[a-z][a-z0-9-]*\\s*>(?=[ \\t]*(?:\\n|$))[\\s\\S]*?(?:(?:\\n[ 	]*)+\\n|$))", "i").replace("comment", ke).replace("tag", he).replace("attribute", /[ \t]+[a-zA-Z:_][\w.:-]*(?:[ \t]*=[ \t]*"[^"\n]*"|[ \t]*=[ \t]*'[^'\n]*'|[ \t]*=[ \t]*[^\s"'=<>`]+)?/).getRegex();
  var Ce = (l3) => g(de).replace("hr", V).replace("heading", " {0,3}#{1,6}(?:\\s|$)").replace("|lheading", "").replace("|table", "").replace("blockquote", " {0,3}>").replace("fences", " {0,3}(?:`{3,}(?=[^`\\n]*(?:\\n|$))|~~~)[^\\n]*(?:\\n|$)").replace("list", l3).replace("html", J).getRegex();
  var Je = Ce(/ {0,3}(?:[*+-]|1[.)])[ \t]+[^ \t\n]/);
  var Ye = Ce(/ {0,3}(?:[*+-]|\d{1,9}[.)])(?:[ \t]|\n|$)/);
  var et = g(/^( {0,3}> ?(?:(?![ \t]*(?:\n|$))(paragraph)|[^\n]*)(?:\n|$))+/).replace("paragraph", Ye).getRegex();
  var fe = { blockquote: et, code: Ne, def: Ke, fences: Fe, heading: Qe, hr: V, html: Ve, lheading: Le, list: Xe, newline: Ge, paragraph: Je, table: q, text: Ue };
  var Pe = g("^ *([^\\n ].*)\\n {0,3}((?:\\| *)?:?-+:? *(?:\\| *:?-+:? *)*(?:\\| *)?)(?:\\n((?:(?! *\\n|hr|heading|blockquote|code|fences|list|html).*(?:\\n|$))*)\\n*|$)").replace("hr", V).replace("heading", " {0,3}#{1,6}(?:\\s|$)").replace("blockquote", " {0,3}>").replace("code", "(?: {4}| {0,3}	)[^\\n]").replace("fences", " {0,3}(?:`{3,}(?=[^`\\n]*(?:\\n|$))|~~~)[^\\n]*(?:\\n|$)").replace("list", " {0,3}(?:[*+-]|1[.)])[ \\t]").replace("html", J).getRegex();
  var tt = { ...fe, lheading: We, table: Pe, paragraph: g(de).replace("hr", V).replace("heading", " {0,3}#{1,6}(?:\\s|$)").replace("|lheading", "").replace("table", Pe).replace("blockquote", " {0,3}>").replace("fences", " {0,3}(?:`{3,}(?=[^`\\n]*(?:\\n|$))|~~~)[^\\n]*(?:\\n|$)").replace("list", " {0,3}(?:[*+-]|1[.)])[ \\t]+[^ \\t\\n]").replace("html", J).getRegex() };
  var nt = { ...fe, html: g(`^ *(?:comment(?: *\\n|\\s*$)|<(tag)[\\s\\S]+?</\\1>(?: *\\n{2,}|\\s*$)|<tag(?:"[^"]*"|'[^']*'|\\s[^'"/>\\s]*)*?/?>(?: *\\n{2,}|\\s*$))`).replace("comment", ke).replace(/tag/g, "(?!(?:a|em|strong|small|s|cite|q|dfn|abbr|data|time|code|var|samp|kbd|sub|sup|i|b|u|mark|ruby|rt|rp|bdi|bdo|span|br|wbr|ins|del|img)\\b)\\w+(?!:|[^\\w\\s@]*@)\\b").getRegex(), def: /^ *\[([^\]]+)\]: *<?([^\s>]+)>?(?: +(["(][^\n]+[")]))? *(?:\n+|$)/, heading: /^(#{1,6})(.*)(?:\n+|$)/, fences: q, lheading: /^(.+?)\n {0,3}(=+|-+) *(?:\n+|$)/, paragraph: g(de).replace("hr", V).replace("heading", ` *#{1,6} *[^
]`).replace("|table", "").replace("blockquote", " {0,3}>").replace("|fences", "").replace("|list", "").replace("|html", "").replace("|tag", "").replace("lheading", Le).getRegex() };
  var rt = /^\\([!"#$%&'()*+,\-./:;<=>?@\[\]\\^_`{|}~])/;
  var st = /^(`+)([^`]|[^`][\s\S]*?[^`])\1(?!`)/;
  var Ie = /^( {2,}|\\)\n(?!\s*$)[ \t]*/;
  var it = /^(`+|[^`])(?:(?= {2,}\n)|[\s\S]*?(?:(?=[\\<!\[`*_]|\b_|$)|[^ ](?= {2,}\n)))/;
  var L = /[\p{P}\p{S}]/u;
  var N = /[\s\p{P}\p{S}]/u;
  var Y = /[^\s\p{P}\p{S}]/u;
  var ot = g(/^((?![*_])punctSpace)/, "u").replace(/punctSpace/g, N).getRegex();
  var at2 = /[\p{Pi}\p{Ps}"']/u;
  var Ae = /(?!~)[\p{P}\p{S}]/u;
  var lt = /(?!~)[\s\p{P}\p{S}]/u;
  var ut = /(?:[^\s\p{P}\p{S}]|~)/u;
  var pt = g(/link|precode-code|html/, "g").replace("link", /\[(?:[^\[\]`]|(?<a>`+)[^`]+\k<a>(?!`))*?\]\((?:\\[\s\S]|[^\\\(\)]|\((?:\\[\s\S]|[^\\\(\)])*\))*\)/).replace("precode-", _e ? "(?<!`)()" : "(^^|[^`])").replace("code", /(?<b>`+)[^`]+\k<b>(?!`)/).replace("html", /<(?! )[^<>]*?>/).getRegex();
  var Ee = /^(?:\*+(?:((?!\*)punct)|([^\s*]))?)|^_+(?:((?!_)punct)|([^\s_]))?/;
  var ct = g(Ee, "u").replace(/punct/g, L).getRegex();
  var ht = g(Ee, "u").replace(/punct/g, Ae).getRegex();
  var dt = /^(?:\*+(?:((?!\*)(?!openQuote)punct)|([^\s*]))?)|^_+(?:((?!_)(?!openQuote)punct)|([^\s_]))?/;
  var gt = g(dt, "u").replace(/openQuote/g, at2).replace(/punct/g, L).getRegex();
  var ze = "^[^_*]*?__[^_*]*?\\*[^_*]*?(?=__)|[^*]+(?=[^*])|(?!\\*)punct(\\*+)(?=[\\s]|$)|notPunctSpace(\\*+)(?!\\*)(?=punctSpace|$)|(?!\\*)punctSpace(\\*+)(?=notPunctSpace)|[\\s](\\*+)(?!\\*)(?=punct)|(?!\\*)punct(\\*+)(?!\\*)(?=punct)|notPunctSpace(\\*+)(?=notPunctSpace)";
  var kt = g(ze, "gu").replace(/notPunctSpace/g, Y).replace(/punctSpace/g, N).replace(/punct/g, L).getRegex();
  var ft = g(ze, "gu").replace(/notPunctSpace/g, ut).replace(/punctSpace/g, lt).replace(/punct/g, Ae).getRegex();
  var mt = "^[^_*]*?__[^_*]*?\\*[^_*]*?(?=__)|[^*]+(?=[^*])|(?!\\*)punct(\\*+)(?=[\\s]|$)|notPunctSpace(\\*+)(?!\\*)(?=punctSpace|$)|(?!\\*)[\\s](\\*+)(?=notPunctSpace)|[\\s](\\*+)(?!\\*)(?=punct)|(?!\\*)punct(\\*+)(?!\\*)(?=punct)|(?:(?!\\*)punct|notPunctSpace)(\\*+)(?!\\*)(?=notPunctSpace)";
  var xt = g(mt, "gu").replace(/notPunctSpace/g, Y).replace(/punctSpace/g, N).replace(/punct/g, L).getRegex();
  var bt = g("^[^_*]*?\\*\\*[^_*]*?_[^_*]*?(?=\\*\\*)|[^_]+(?=[^_])|(?!_)punct(_+)(?=[\\s]|$)|notPunctSpace(_+)(?!_)(?=punctSpace|$)|(?!_)punctSpace(_+)(?=notPunctSpace)|[\\s](_+)(?!_)(?=punct)|(?!_)punct(_+)(?!_)(?=punct)", "gu").replace(/notPunctSpace/g, Y).replace(/punctSpace/g, N).replace(/punct/g, L).getRegex();
  var Rt = "^[^_*]*?\\*\\*[^_*]*?_[^_*]*?(?=\\*\\*)|[^_]+(?=[^_])|(?!_)punct(_+)(?=[\\s]|$)|notPunctSpace(_+)(?!_)(?=punctSpace|$)|(?!_)[\\s](_+)(?=notPunctSpace)|[\\s](_+)(?!_)(?=punct)|(?!_)punct(_+)(?!_)(?=punct)|(?:(?!_)punct|notPunctSpace)(_+)(?!_)(?=notPunctSpace)";
  var Tt = g(Rt, "gu").replace(/notPunctSpace/g, Y).replace(/punctSpace/g, N).replace(/punct/g, L).getRegex();
  var Ot = g(/^~~?(?:((?!~)punct)|[^\s~])/, "u").replace(/punct/g, L).getRegex();
  var wt = "^[^~]+(?=[^~])|(?!~)punct(~~?)(?=[\\s]|$)|notPunctSpace(~~?)(?!~)(?=punctSpace|$)|(?!~)punctSpace(~~?)(?=notPunctSpace)|[\\s](~~?)(?!~)(?=punct)|(?!~)punct(~~?)(?!~)(?=punct)|notPunctSpace(~~?)(?=notPunctSpace)";
  var Pt = g(wt, "gu").replace(/notPunctSpace/g, Y).replace(/punctSpace/g, N).replace(/punct/g, L).getRegex();
  var yt = g(/\\(punct)/, "gu").replace(/punct/g, L).getRegex();
  var St = g(/(`+)(?:[^`]|[^`][\s\S]*?[^`])\1(?!`)|`+|\\(punct)/, "gu").replace(/punct/g, L).getRegex();
  var _t = g(/^<(scheme:[^\s\x00-\x1f<>]*|email)>/).replace("scheme", /[a-zA-Z][a-zA-Z0-9+.-]{1,31}/).replace("email", /[a-zA-Z0-9.!#$%&'*+/=?^_`{|}~-]+(@)[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?(?:\.[a-zA-Z0-9](?:[a-zA-Z0-9-]{0,61}[a-zA-Z0-9])?)+(?![-_])/).getRegex();
  var $t = g(ke).replace("(?:-->|$)", "-->").getRegex();
  var Lt = g("^comment|^</[a-zA-Z][a-zA-Z0-9-]*\\s*>|^<[a-zA-Z][a-zA-Z0-9-]*(?:attribute)*?\\s*/?>|^<\\?[\\s\\S]*?\\?>|^<![a-zA-Z]+\\s[\\s\\S]*?>|^<!\\[CDATA\\[[\\s\\S]*?\\]\\]>").replace("comment", $t).replace("attribute", /\s+[a-zA-Z:_][\w.:-]*(?:\s*=\s*"[^"]*"|\s*=\s*'[^']*'|\s*=\s*[^\s"'=<>`]+)?/).getRegex();
  var Me = /\[(?:\\[\s\S]|[^\[\]\\])*\]/;
  var ie = g(/(?:\[(?:brackets|\\[\s\S]|[^\[\]\\])*\]|\\[\s\S]|`+(?!`)[^`]*?`+(?!`)|``+(?=\])|[^\[\]\\`])*?/).replace("brackets", Me).getRegex();
  var Ct = g(/^!?\[(label)\]\([ \t\n]*(href)(?:(?:[ \t]+(?:\n[ \t]*)?|\n[ \t]*)(title))?[ \t\n]*\)/).replace("label", ie).replace("href", /<(?:\\.|[^\n<>\\])*>|(?!<)[^ \t\n\x00-\x1f]+|(?=\))/).replace("title", /"(?:\\[\s\S]|[^"\\])*"|'(?:\\[\s\S]|[^'\\])*'|\((?:\\[\s\S]|[^)\\])*\)/).getRegex();
  var It = g(/^!?\[(label)\]\[(ref)\]/).replace("label", ie).replace("ref", ge).getRegex();
  var At = g(/^!?\[(ref)\](?:\[\])?/).replace("ref", ge).getRegex();
  var ye = /(?!\s*\])(?:\\[\s\S]|[^\[\]\\]){1,999}/;
  var Et = g(/(?:[^\[\]\\`]*(?:\[(?:brackets|\\[\s\S]|[^\[\]\\])*\]|\\[\s\S]|`+(?!`)[^`]*?`+(?!`)|``+(?=\]))){0,999}?[^\[\]\\`]*?/).replace("brackets", Me).getRegex();
  var zt = g("reflink|nolink(?!\\()", "g").replace("reflink", g(/^!?\[(label)\]\[(ref)\]/).replace("label", Et).replace("ref", ye).getRegex()).replace("nolink", g(/^!?\[(ref)\](?:\[\])?/).replace("ref", ye).getRegex()).getRegex();
  var Se = /[hH][tT][tT][pP][sS]?|[fF][tT][pP]/;
  var Mt = /[A-Za-z0-9._+-]+@[a-zA-Z0-9-_]+(?:\.[a-zA-Z0-9-_]*[a-zA-Z0-9])+(?![\w-])/;
  var Bt = g(/(?:mailto:email|xmpp:email(?:\/[A-Za-z0-9@.]+)?)/).replace(/email/g, Mt).getRegex();
  var me = { _backpedal: q, anyPunctuation: yt, anyPunctuationOutsideCode: St, autolink: _t, blockSkip: pt, br: Ie, code: st, del: q, delLDelim: q, delRDelim: q, emStrongLDelim: ct, emStrongRDelimAst: kt, emStrongRDelimUnd: bt, escape: rt, link: Ct, nolink: At, punctuation: ot, reflink: It, reflinkSearch: zt, tag: Lt, text: it, url: q };
  var Dt = { ...me, emStrongLDelim: gt, emStrongRDelimAst: xt, emStrongRDelimUnd: Tt, link: g(/^!?\[(label)\]\((.*?)\)/).replace("label", ie).getRegex(), reflink: g(/^!?\[(label)\]\s*\[([^\]]*)\]/).replace("label", ie).getRegex() };
  var pe = { ...me, emStrongRDelimAst: ft, emStrongLDelim: ht, delLDelim: Ot, delRDelim: Pt, url: g(/^emailProtocol|^((?:protocol):\/\/|www\.)(?:[a-zA-Z0-9\-]+\.?)+[^\s<]*|^email/).replace("emailProtocol", Bt).replace("protocol", Se).replace("email", /[A-Za-z0-9._+-]+(@)[a-zA-Z0-9-_]+(?:\.[a-zA-Z0-9-_]*[a-zA-Z0-9])+(?![\w-])/).getRegex(), _backpedal: /(?:[^?!.,:;*_'"~()&]+|\([^)]*\)|&(?![a-zA-Z0-9]+;$)|[?!.,:;*_'"~)]+(?!$))+/, del: /^(~~?)(?=[^\s~])((?:\\[\s\S]|[^\\])*?(?:\\[\s\S]|[^\s~\\]))\1(?=[^~]|$)/, text: g(/^(?:[^a-zA-Z0-9](?=emailProtocol)|(`+|~+|[^`~])(?:(?=[`~])|(?= {2,}\n)|(?=[a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-]+@)|[\s\S]*?(?:(?=[\\<!\[`*~_]|\b_|protocol:\/\/|wwwStart|$)|[^ ](?= {2,}\n)|[^a-zA-Z0-9](?=emailProtocol)|[^a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-](?=[a-zA-Z0-9.!#$%&'*+\/=?_`{\|}~-]+@))))/).replace("protocol", Se).replace(/emailProtocol/g, /(?:mailto|xmpp):/).replace("wwwStart", _e ? "(?<![^\\s*_~(])www\\." : "www\\.").getRegex() };
  var qt = { ...pe, br: g(Ie).replace("{2,}", "*").getRegex(), text: g(pe.text).replace("\\b_", "\\b_| {2,}\\n").replace(/\{2,\}/g, "*").getRegex() };
  var ee = { normal: fe, gfm: tt, pedantic: nt };
  var F = { normal: me, gfm: pe, breaks: qt, pedantic: Dt };
  var vt = { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" };
  var Be = (l3) => vt[l3];
  function y(l3, e) {
    if (e) {
      if (O.escapeTest.test(l3)) return l3.replace(O.escapeReplace, Be);
    } else if (O.escapeTestNoEncode.test(l3)) return l3.replace(O.escapeReplaceNoEncode, Be);
    return l3;
  }
  function De(l3) {
    return O.numericCharacterReference.test(l3) ? l3.replace(O.numericCharacterReferenceOrAmpersand, (e, t, n) => {
      if (t === void 0 && n === void 0) return "&amp;";
      let r = t === void 0 ? Number.parseInt(n, 16) : Number.parseInt(t, 10);
      return r === 0 || r > 1114111 || r >= 55296 && r <= 57343 ? "�" : r === 38 ? "&amp;" : String.fromCodePoint(r);
    }) : l3;
  }
  function xe(l3) {
    try {
      l3 = encodeURI(l3).replace(O.percentDecode, "%");
    } catch {
      return null;
    }
    return l3;
  }
  function be(l3, e) {
    let t = l3.replace(O.findPipe, (s, o, i) => {
      let a = false, c = o;
      for (; --c >= 0 && i[c] === "\\"; ) a = !a;
      return a ? "|" : " |";
    }), n = t.split(O.splitPipe), r = 0;
    if (n[0].trim() || n.shift(), n.length > 0 && !n.at(-1)?.trim() && n.pop(), e) if (n.length > e) n.splice(e);
    else for (; n.length < e; ) n.push("");
    for (; r < n.length; r++) n[r] = n[r].trim().replace(O.slashPipe, "|");
    return n;
  }
  function C(l3, e, t) {
    let n = l3.length;
    if (n === 0) return "";
    let r = 0;
    for (; r < n; ) {
      let s = l3.charAt(n - r - 1);
      if (s === e && !t) r++;
      else if (s !== e && t) r++;
      else break;
    }
    return l3.slice(0, n - r);
  }
  function Re(l3) {
    let e = l3.split(`
`), t = e.length - 1;
    for (; t >= 0 && O.blankLine.test(e[t]); ) t--;
    return e.length - t <= 2 ? l3 : e.slice(0, t + 1).join(`
`);
  }
  function W(l3) {
    return l3.trim().replace(O.multipleSpaceGlobal, " ").toLowerCase().toUpperCase().toLowerCase();
  }
  function Te(l3, e) {
    if (l3.indexOf(e[0]) === -1 && l3.indexOf(e[1]) === -1) return -1;
    let t = 0;
    for (let n = 0; n < l3.length; n++) if (l3[n] === "\\") n++;
    else if (l3[n] === e[0]) t++;
    else if (l3[n] === e[1] && (t--, t < 0)) return n;
    return t > 0 ? -2 : -1;
  }
  var Q = /* @__PURE__ */ new WeakMap();
  function Oe(l3) {
    let e = { "*": -1, _: -1 }, t = -1, n = l3.length;
    for (let r = 0; r < n; r++) {
      let s = l3[r];
      if (s !== "*" && s !== "_" && s !== "~") continue;
      let o = r === 0 ? `
` : l3[r - 1], i = r + 1;
      for (; i < n && l3[i] === s; ) i++;
      o !== " " && o !== "	" && o !== `
` && o !== "\r" && o !== "\f" && (s === "~" ? t = r : e[s] = r), r = i - 1;
    }
    return { maskedSrc: l3, lastPossibleEmStrongCloserIndex: e, lastPossibleDelCloserIndex: t };
  }
  function qe(l3, e) {
    let t = Oe(e), n = Q.get(l3);
    n ? n.push(t) : Q.set(l3, [t]);
  }
  function ve(l3) {
    let e = Q.get(l3);
    e && (e.pop(), e.length === 0 && Q.delete(l3));
  }
  function oe(l3, e, t) {
    let n = Q.get(l3)?.at(-1);
    return n && n.maskedSrc === e ? n.lastPossibleEmStrongCloserIndex[t] : Oe(e).lastPossibleEmStrongCloserIndex[t];
  }
  function ae(l3, e) {
    let t = Q.get(l3)?.at(-1);
    return t && t.maskedSrc === e ? t.lastPossibleDelCloserIndex : Oe(e).lastPossibleDelCloserIndex;
  }
  function te(l3, e = 0) {
    let t = e, n = "";
    for (let r of l3) if (r === "	") {
      let s = 4 - t % 4;
      n += " ".repeat(s), t += s;
    } else n += r, t++;
    return n;
  }
  function Ht(l3, e) {
    let t = "";
    for (let n = 0; n < l3.length; n++) {
      if (l3[n] === "`") {
        let r = e.inline.code.exec(l3.slice(n));
        if (r) {
          t += r[0], n += r[0].length - 1;
          continue;
        }
      }
      if (l3[n] === "\\" && (l3[n + 1] === "[" || l3[n + 1] === "]")) {
        t += l3[n + 1], n++;
        continue;
      }
      t += l3[n];
    }
    return t;
  }
  function He(l3, e, t, n, r) {
    let s = e.href, o = e.title || null, i = Ht(l3[1], r), a = l3[0].charAt(0) === "!", c = n.state.inLink, u = n.state.linkEmitted, d = n.state.inRawBlock;
    n.state.inLink = true, n.state.linkEmitted = false;
    let h = n.inlineTokens(i), p = n.state.linkEmitted;
    if (n.state.linkEmitted = u, n.state.inLink = c, !a) {
      if (p) {
        n.state.inRawBlock = d;
        return;
      }
      n.state.linkEmitted = true;
    }
    return { type: a ? "image" : "link", raw: t, href: s, title: o, text: i, tokens: h };
  }
  function Zt(l3, e, t) {
    let n = l3.match(t.other.indentCodeCompensation);
    if (n === null) return e;
    let r = n[1];
    return e.split(`
`).map((s) => {
      let o = s.match(t.other.beginningSpace);
      if (o === null) return s;
      let [i] = o;
      return s.slice(Math.min(i.length, r.length));
    }).join(`
`);
  }
  function Ze(l3, e, t, n) {
    if (!e.includes("<")) return false;
    for (let r = 0; r < e.length; r++) {
      if (e[r] === "\\") {
        r++;
        continue;
      }
      if (e[r] === "`") {
        let i = n.inline.code.exec(e.slice(r));
        if (i) {
          r += i[0].length - 1;
          continue;
        }
      }
      if (e[r] !== "<") continue;
      let s = l3.slice(t + r), o = n.inline.tag.exec(s) || n.inline.autolink.exec(s);
      if (o) {
        if (o[0].length > e.length - r) return true;
        r += o[0].length - 1;
      }
    }
    return false;
  }
  var _ = class {
    options;
    rules;
    lexer;
    constructor(e) {
      this.options = e || S;
    }
    space(e) {
      let t = this.rules.block.newline.exec(e);
      if (t && t[0].length > 0) return { type: "space", raw: t[0] };
    }
    code(e) {
      let t = this.rules.block.code.exec(e);
      if (t) {
        let n = this.options.pedantic ? t[0] : Re(t[0]), r = n.replace(this.rules.other.codeRemoveIndent, "");
        return { type: "code", raw: n, codeBlockStyle: "indented", text: r };
      }
    }
    fences(e) {
      let t = this.rules.block.fences.exec(e);
      if (t) {
        let n = t[0], r = Zt(n, t[3] || "", this.rules);
        return t[3] !== void 0 && (r === "" || r.endsWith(`
`)) && (r += `
`), { type: "code", raw: n, lang: t[2] ? t[2].trim().replace(this.rules.inline.anyPunctuation, "$1") : t[2], text: r };
      }
    }
    heading(e) {
      let t = this.rules.block.heading.exec(e);
      if (t) {
        let n = t[2].trim();
        if (this.rules.other.endingHash.test(n)) {
          let r = C(n, "#");
          (this.options.pedantic || !r || this.rules.other.endingSpaceTabChar.test(r)) && (n = r.trim());
        }
        return { type: "heading", raw: C(t[0], `
`), depth: t[1].length, text: n, tokens: this.lexer.inline(n) };
      }
    }
    hr(e) {
      let t = this.rules.block.hr.exec(e);
      if (t) return { type: "hr", raw: C(t[0], `
`) };
    }
    blockquote(e) {
      let t = this.rules.block.blockquote.exec(e);
      if (t) {
        let n = C(t[0], `
`).split(`
`), r = "", s = "", o = [];
        for (; n.length > 0; ) {
          let i = false, a = [], c;
          for (c = 0; c < n.length; c++) if (this.rules.other.blockquoteStart.test(n[c])) a.push(n[c]), i = true;
          else if (!i) a.push(n[c]);
          else break;
          n = n.slice(c);
          let u = a.join(`
`), d = u.replace(this.rules.other.blockquoteMarkerWhitespace, (k, m, b) => b.startsWith(" ") ? m + " " + b.slice(1) : m + te(b, m.length)).replace(this.rules.other.blockquoteSetextReplace, `
    $1`).replace(this.rules.other.blockquoteSetextReplace2, "");
          r = r ? `${r}
${u}` : u, s = s ? `${s}
${d}` : d;
          let h = this.lexer.state.top;
          if (this.lexer.state.top = true, this.lexer.blockTokens(d, o, true), this.lexer.state.top = h, n.length === 0) break;
          let p = o.at(-1);
          if (p?.type === "code" || p?.type === "heading" || p?.type === "hr" || p?.type === "html" || p?.type === "table") break;
          if (p?.type === "blockquote") {
            let k = p, m = n.join(`
`), b = k.raw + `
` + m.replace(this.rules.other.blockquoteSetextReplace2, ""), f = this.blockquote(b);
            o[o.length - 1] = f;
            let R = b.substring(f.raw.length).replace(/^\n/, ""), E = R ? R.split(`
`).length : 0, T = E ? n.slice(0, -E) : n;
            if (T.length > 0 && (r = `${r}
${T.join(`
`)}`), s = s.substring(0, s.length - k.text.length) + f.text, n = n.slice(T.length), n.length > 0 && this.rules.other.blockquoteStart.test(n[0])) continue;
            break;
          } else if (p?.type === "list") {
            let k = p, m = k.raw + `
` + n.join(`
`), b = this.list(m);
            o[o.length - 1] = b;
            let f = b.raw.length > k.raw.length ? m.slice(k.raw.length + 1, b.raw.length).split(`
`).length : 0;
            if (f > 0) {
              let R = n.slice(0, f).join(`
`);
              r = `${r}
${R}`, s = `${s}
${R}`;
            }
            if (n = n.slice(f), n.length > 0 && !this.rules.other.blockquoteStart.test(n[0])) break;
            continue;
          }
        }
        return { type: "blockquote", raw: r, tokens: o, text: s };
      }
    }
    list(e) {
      let t = this.rules.block.list.exec(e);
      if (t) {
        if (!this.options.pedantic && this.lexer.state.lastToken?.type === "text" && !this.rules.other.listInterruptsParagraph.test(e)) return;
        let n = e, r = () => n.length - e.length, s = t[1].trim(), o = s.length > 1, i = { type: "list", raw: "", ordered: o, start: o ? +s.slice(0, -1) : "", loose: false, items: [] };
        s = o ? `\\d{1,9}\\${s.slice(-1)}` : `\\${s}`, this.options.pedantic && (s = o ? s : "[*+-]");
        let a = this.rules.other.listItemRegex(s), c = false;
        for (; e; ) {
          let h = false, p = "";
          if (!(t = a.exec(e)) || this.rules.block.hr.test(e)) break;
          let k = r();
          e = e.substring(t[0].length);
          let m = t[2].split(`
`, 1)[0], b = t[1].length, f = this.options.pedantic ? te(m, b) : m.replace(this.rules.other.leadingSpaceTab, (H) => te(H, b)), R = e.split(`
`, 1)[0], E = !f.trim(), T = 0;
          if (this.options.pedantic ? (T = 2, p = f.trimStart()) : E ? T = b + 1 : (T = f.search(this.rules.other.nonSpaceChar), T = T > 4 ? 1 : T, p = f.slice(T), T += b), E && this.rules.other.blankLine.test(R) && (e = e.substring(R.length + 1), h = true), !h) {
            let H = this.rules.other.nextBulletRegex(T), K = this.rules.other.hrRegex(T), re = this.rules.other.fencesBeginRegex(T), B = this.options.pedantic ? this.rules.other.pedanticHeadingBeginRegex(T) : this.rules.other.headingBeginRegex(T), X = this.rules.other.htmlBeginRegex(T), se = this.rules.other.blockquoteBeginRegex(T), le = false;
            for (; e; ) {
              let we = e.split(`
`, 1)[0], Z;
              if (R = we, this.options.pedantic ? (R = R.replace(this.rules.other.listReplaceNesting, "  "), Z = R) : Z = R.replace(this.rules.other.leadingSpaceTab, ($) => te($)), re.test(R) || B.test(R) || X.test(R) || se.test(R) || H.test(R) || K.test(R)) break;
              if (Z.search(this.rules.other.nonSpaceChar) >= T || !R.trim()) p += `
` + Z.slice(T), le = false;
              else {
                if (E) break;
                let $ = f;
                if (!this.options.pedantic && !p.includes(`
`) && !f.includes("	")) {
                  let j;
                  for (; !K.test($) && (j = this.rules.other.nestedBlockMarker.exec($)); ) $ = $.slice(j[0].length);
                  if (!$.trim()) break;
                }
                if ($.replace(this.rules.other.tabCharGlobal, "    ").search(this.rules.other.nonSpaceChar) >= 4 || re.test($) || B.test($) || X.test($) || K.test($)) break;
                if (!this.options.pedantic && !le) {
                  let j = f.replace(this.rules.other.nestedContainerMarkers, "");
                  if (this.rules.block.fences.test(j) || this.rules.block.heading.test(j) || this.rules.block.hr.test(j)) break;
                }
                let je = !this.options.pedantic && /^ {0,3}(?:=+|-+) *$/.test(R) && this.rules.block.lheading.test(`${f}
${R}`) ? `    ${Z.replace(/^ {0,3}/, "")}` : R;
                p += `
` + je, le = true;
              }
              E = !R.trim(), e = e.substring(we.length + 1), f = Z.slice(T);
            }
          }
          let U = n.slice(k, r());
          i.loose || (c ? i.loose = true : this.rules.other.doubleBlankLine.test(U) && (c = true)), i.items.push({ type: "list_item", raw: U, task: !!this.options.gfm && this.rules.other.listIsTask.test(p), loose: false, text: p, tokens: [] });
        }
        let u = i.items.at(-1);
        if (u) u.raw = u.raw.trimEnd(), u.text = u.text.trimEnd();
        else return;
        i.raw = n.slice(0, r()).trimEnd();
        let d = [];
        for (let h of i.items) if (this.lexer.state.top = false, d.push(this.lexer.inlineQueue.length), h.tokens = this.lexer.blockTokens(h.text, []), !i.loose) {
          let p = h.tokens.filter((m) => m.type === "space"), k = p.length > 0 && p.some((m) => this.rules.other.anyLine.test(m.raw));
          i.loose = k;
        }
        for (let h = 0; h < i.items.length; h++) {
          let p = i.items[h], k = p.tokens[0];
          if (p.task && (k?.type === "text" || k?.type === "paragraph")) {
            p.text = p.text.replace(this.rules.other.listReplaceTask, ""), k.raw = k.raw.replace(this.rules.other.listReplaceTask, ""), k.text = k.text.replace(this.rules.other.listReplaceTask, "");
            let m = this.lexer.inlineQueue;
            for (let f = d[h]; f < m.length; f++) if (m[f].tokens === k.tokens) {
              m[f].src = m[f].src.replace(this.rules.other.listReplaceTask, "");
              break;
            }
            let b = this.rules.other.listTaskCheckbox.exec(p.raw);
            if (b) {
              let f = { type: "checkbox", raw: b[0] + " ", checked: b[0] !== "[ ]" };
              p.checked = f.checked, i.loose ? p.tokens[0] && ["paragraph", "text"].includes(p.tokens[0].type) && "tokens" in p.tokens[0] && p.tokens[0].tokens ? (p.tokens[0].raw = f.raw + p.tokens[0].raw, p.tokens[0].text = f.raw + p.tokens[0].text, p.tokens[0].tokens.unshift(f)) : p.tokens.unshift({ type: "paragraph", raw: f.raw, text: f.raw, tokens: [f] }) : p.tokens.unshift(f);
            }
          } else p.task && (p.task = false);
        }
        if (i.loose) for (let h of i.items) {
          h.loose = true;
          for (let p of h.tokens) p.type === "text" && (p.type = "paragraph");
        }
        return i;
      }
    }
    html(e) {
      let t = this.rules.block.html.exec(e);
      if (t) {
        if (this.lexer.state.lastToken?.type === "paragraph" && !this.rules.other.htmlBeginRegex(4).test(e)) return;
        let n = Re(t[0]);
        return { type: "html", block: true, raw: n, pre: t[1] === "pre" || t[1] === "script" || t[1] === "style", text: n };
      }
    }
    def(e) {
      let t = this.rules.block.def.exec(e);
      if (t) {
        if (!this.rules.other.startAngleBracket.test(t[2]) && Te(t[2], "()") !== -1) return;
        let n = W(t[1]), r = t[2] ? t[2].replace(this.rules.other.hrefBrackets, "$1").replace(this.rules.inline.anyPunctuation, "$1") : "", s = t[3] ? t[3].substring(1, t[3].length - 1).replace(this.rules.inline.anyPunctuation, "$1") : t[3];
        return { type: "def", tag: n, raw: C(t[0], `
`), href: r, title: s };
      }
    }
    table(e) {
      let t = this.rules.block.table.exec(e);
      if (!t || !this.rules.other.tableDelimiter.test(t[2])) return;
      let n = be(t[1]), r = t[2].replace(this.rules.other.tableAlignChars, "").split("|"), s = t[3]?.trim() ? t[3].replace(this.rules.other.tableRowBlankLine, "").split(`
`) : [], o = { type: "table", raw: C(t[0], `
`), header: [], align: [], rows: [] };
      if (n.length === r.length) {
        for (let i of r) this.rules.other.tableAlignRight.test(i) ? o.align.push("right") : this.rules.other.tableAlignCenter.test(i) ? o.align.push("center") : this.rules.other.tableAlignLeft.test(i) ? o.align.push("left") : o.align.push(null);
        for (let i = 0; i < n.length; i++) o.header.push({ text: n[i], tokens: this.lexer.inline(n[i]), header: true, align: o.align[i] });
        for (let i of s) o.rows.push(be(i, o.header.length).map((a, c) => ({ text: a, tokens: this.lexer.inline(a), header: false, align: o.align[c] })));
        return o;
      }
    }
    lheading(e) {
      let t = this.rules.block.lheading.exec(e);
      if (t) {
        let n = t[1].trim();
        return { type: "heading", raw: C(t[0], `
`), depth: t[2].charAt(0) === "=" ? 1 : 2, text: n, tokens: this.lexer.inline(n) };
      }
    }
    paragraph(e) {
      let t = this.rules.block.paragraph.exec(e);
      if (t) {
        let n = t[1].charAt(t[1].length - 1) === `
` ? t[1].slice(0, -1) : t[1];
        return { type: "paragraph", raw: t[0], text: n, tokens: this.lexer.inline(n) };
      }
    }
    text(e) {
      let t = this.rules.block.text.exec(e);
      if (t) return { type: "text", raw: t[0], text: t[0], tokens: this.lexer.inline(t[0]) };
    }
    escape(e) {
      if (e.charCodeAt(0) !== 92) return;
      let t = this.rules.inline.escape.exec(e);
      if (t) return { type: "escape", raw: t[0], text: t[1] };
    }
    tag(e) {
      if (e.charCodeAt(0) !== 60) return;
      let t = this.rules.inline.tag.exec(e);
      if (t) return !this.lexer.state.inLink && this.rules.other.startATag.test(t[0]) ? this.lexer.state.inLink = true : this.lexer.state.inLink && this.rules.other.endATag.test(t[0]) && (this.lexer.state.inLink = false), !this.lexer.state.inRawBlock && this.rules.other.startPreScriptTag.test(t[0]) ? this.lexer.state.inRawBlock = true : this.lexer.state.inRawBlock && this.rules.other.endPreScriptTag.test(t[0]) && (this.lexer.state.inRawBlock = false), { type: "html", raw: t[0], inLink: this.lexer.state.inLink, inRawBlock: this.lexer.state.inRawBlock, block: false, text: t[0] };
    }
    link(e) {
      if (this.lexer.state.linkParenPossible === false) return;
      let t = e.charCodeAt(0);
      if (t !== 91 && t !== 33) return;
      let n = this.rules.inline.link.exec(e);
      if (n) {
        let r = n[0].charAt(0) === "!" ? 2 : 1;
        if (!this.options.pedantic && Ze(e, n[1], r, this.rules)) return;
        let s = n[2].trim();
        if (!this.options.pedantic && this.rules.other.startAngleBracket.test(s)) {
          if (!this.rules.other.endAngleBracket.test(s)) return;
          let c = C(s.slice(0, -1), "\\");
          if ((s.length - c.length) % 2 === 0) return;
        } else {
          let c = Te(n[2], "()");
          if (c === -2) return;
          if (c > -1) {
            let d = (n[0].indexOf("!") === 0 ? 5 : 4) + n[1].length + c;
            n[2] = n[2].substring(0, c), n[0] = n[0].substring(0, d).trim(), n[3] = "";
          }
        }
        let o = C(n[0].slice(0, -1), "\\");
        if ((n[0].length - o.length) % 2 === 0) return;
        let i = n[2], a = "";
        if (this.options.pedantic) {
          let c = this.rules.other.pedanticHrefTitle.exec(i);
          c && (i = c[1], a = c[3]);
        } else a = n[3] ? n[3].slice(1, -1) : "";
        return i = i.trim(), this.rules.other.startAngleBracket.test(i) && (this.options.pedantic && !this.rules.other.endAngleBracket.test(s) ? i = i.slice(1) : i = i.slice(1, -1)), He(n, { href: i && i.replace(this.rules.inline.anyPunctuation, "$1"), title: a && a.replace(this.rules.inline.anyPunctuation, "$1") }, n[0], this.lexer, this.rules);
      }
    }
    reflink(e, t) {
      let n = e.charCodeAt(0);
      if (n !== 91 && n !== 33) return;
      let r;
      if ((r = this.rules.inline.reflink.exec(e)) || (r = this.rules.inline.nolink.exec(e))) {
        let s = r[0].charAt(0) === "!" ? 2 : 1;
        if (!this.options.pedantic && Ze(e, r[1], s, this.rules)) return;
        let o = t[W(r[2] || r[1])];
        if (!o) {
          let i = r[0].charAt(0);
          return { type: "text", raw: i, text: i };
        }
        return He(r, o, r[0], this.lexer, this.rules);
      }
    }
    emStrong(e, t, n = "") {
      let r = this.rules.inline.emStrongLDelim.exec(e);
      if (!r || !r[1] && !r[2] && !r[3] && !r[4]) return;
      let s = r[0][0], o = n === s, i = t.length - e.length, a = i;
      for (; !this.options.pedantic && a > 0 && t[a - 1] === s; ) a--;
      let c = [...t.slice(Math.max(0, a - 2), a)].at(-1) ?? "", u = c === "*" || c === "_" || !!this.rules.inline.punctuation.exec(c);
      a < i && (n = c);
      let d = a < i ? u : n === "*" || n === "_" || !!this.rules.inline.punctuation.exec(n);
      if (r[4] && n.match(this.rules.other.unicodeAlphaNumeric)) return;
      let h = r[1] || r[3] || "";
      if (!h || !n || d) {
        let p = [...r[0]].length - 1, k, m, b = p, f = 0, R = i - a + p, E = !this.options.pedantic && !!c.trim() && (!!h || s === "*" && !u);
        if (s !== "*" && s !== "_") return;
        let T = s === "*" ? this.rules.inline.emStrongRDelimAst : this.rules.inline.emStrongRDelimUnd, U = oe(this, t, s), H = t.length - e.length + p;
        if (U < H) return;
        t = t.slice(-1 * e.length + p);
        let K = U - H;
        for (T.lastIndex = 0; (r = T.exec(t)) !== null && !(r.index > K); ) {
          if (k = r[1] || r[2] || r[3] || r[4] || r[5] || r[6], !k) continue;
          if (m = [...k].length, r[3] || r[4]) {
            b += m;
            continue;
          } else if ((r[5] || r[6] || E) && R % 3 && !((R + m) % 3)) {
            if (o && (r[5] || r[6])) break;
            f += m;
            continue;
          }
          if (b -= m, b > 0) continue;
          m = Math.min(m, m + b + f);
          let re = [...r[0]][0].length, B = e.slice(0, p + r.index + re + m);
          if (Math.min(p, m) % 2) {
            let se = B.slice(1, -1);
            return { type: "em", raw: B, text: se, tokens: this.lexer.inlineTokens(se) };
          }
          let X = B.slice(2, -2);
          return { type: "strong", raw: B, text: X, tokens: this.lexer.inlineTokens(X) };
        }
      }
    }
    codespan(e) {
      if (e.charCodeAt(0) !== 96) return;
      let t = this.rules.inline.code.exec(e);
      if (t) {
        let n = t[2].replace(this.rules.other.newLineCharGlobal, " "), r = this.rules.other.nonSpaceChar.test(n), s = this.rules.other.startingSpaceChar.test(n) && this.rules.other.endingSpaceChar.test(n);
        return r && s && (n = n.substring(1, n.length - 1)), { type: "codespan", raw: t[0], text: n };
      }
    }
    br(e) {
      let t = e.charCodeAt(0);
      if (t !== 32 && t !== 92 && t !== 10) return;
      let n = this.rules.inline.br.exec(e);
      if (n) return { type: "br", raw: n[0] };
    }
    del(e, t, n = "") {
      if (e.charCodeAt(0) !== 126) return;
      let r = this.rules.inline.delLDelim.exec(e);
      if (!r) return;
      if (!(r[1] || "") || !n || this.rules.inline.punctuation.exec(n)) {
        let o = [...r[0]].length - 1, i, a, c = o, u = this.rules.inline.delRDelim, d = ae(this, t), h = t.length - e.length + o;
        if (d < h) return;
        t = t.slice(-1 * e.length + o);
        let p = d - h;
        for (u.lastIndex = 0; (r = u.exec(t)) !== null && !(r.index > p); ) {
          if (i = r[1] || r[2] || r[3] || r[4] || r[5] || r[6], !i || (a = [...i].length, a !== o)) continue;
          if (r[3] || r[4]) {
            c += a;
            continue;
          }
          if (c -= a, c > 0) continue;
          a = Math.min(a, a + c);
          let k = [...r[0]][0].length, m = e.slice(0, o + r.index + k + a), b = m.slice(o, -o);
          return { type: "del", raw: m, text: b, tokens: this.lexer.inlineTokens(b) };
        }
      }
    }
    autolink(e) {
      if (e.charCodeAt(0) !== 60) return;
      let t = this.rules.inline.autolink.exec(e);
      if (t) {
        let n, r;
        return t[2] === "@" ? (n = t[1], r = "mailto:" + n) : (n = t[1], r = n), { type: "link", raw: t[0], text: n, href: r, autolink: true, tokens: [{ type: "text", raw: n, text: n }] };
      }
    }
    url(e) {
      let t;
      if (t = this.rules.inline.url.exec(e)) {
        let n, r;
        if (t[2] === "@") n = t[0], r = "mailto:" + n;
        else {
          let s;
          do
            s = t[0], t[0] = this.rules.inline._backpedal.exec(t[0])?.[0] ?? "";
          while (s !== t[0]);
          n = t[0], t[1] === "www." ? r = "http://" + t[0] : r = t[0];
        }
        return { type: "link", raw: t[0], text: n, href: r, autolink: true, tokens: [{ type: "text", raw: n, text: n }] };
      }
    }
    inlineText(e) {
      let t = this.rules.inline.text.exec(e);
      if (t) {
        let n = this.lexer.state.inRawBlock;
        return { type: "text", raw: t[0], text: n ? t[0] : De(t[0]), escaped: n };
      }
    }
  };
  var w = class l {
    tokens;
    options;
    state;
    inlineQueue;
    tokenizer;
    constructor(e) {
      this.tokens = [], this.tokens.links = /* @__PURE__ */ Object.create(null), this.options = e || S, this.options.tokenizer = this.options.tokenizer || new _(), this.tokenizer = this.options.tokenizer, this.tokenizer.options = this.options, this.tokenizer.lexer = this, this.inlineQueue = [], this.state = { inLink: false, inRawBlock: false, linkEmitted: false, linkParenPossible: true, top: true };
      let t = { other: O, block: ee.normal, inline: F.normal };
      this.options.pedantic ? (t.block = ee.pedantic, t.inline = F.pedantic) : this.options.gfm && (t.block = ee.gfm, this.options.breaks ? t.inline = F.breaks : t.inline = F.gfm), this.tokenizer.rules = t;
    }
    static get rules() {
      return { block: ee, inline: F };
    }
    static lex(e, t) {
      return new l(t).lex(e);
    }
    static lexInline(e, t) {
      return new l(t).inlineTokens(e);
    }
    lex(e) {
      e = e.replace(O.carriageReturn, `
`), this.blockTokens(e, this.tokens);
      for (let t = 0; t < this.inlineQueue.length; t++) {
        let n = this.inlineQueue[t];
        this.state.inRawBlock = false, this.inlineTokens(n.src, n.tokens);
      }
      return this.inlineQueue = [], this.tokens;
    }
    blockTokens(e, t = [], n = false) {
      this.tokenizer.lexer = this;
      let r = this.state.lastToken;
      this.options.pedantic && (e = e.replace(O.tabCharGlobal, "    ").replace(O.spaceLine, ""));
      let s = 1 / 0, o, i = this.options.gfm && !this.options.pedantic && this.tokenizer.paragraph === _.prototype.paragraph;
      for (; e; ) {
        if (e.length < s) s = e.length;
        else {
          this.infiniteLoopError(e.charCodeAt(0));
          break;
        }
        this.state.lastToken = t.at(-1);
        let a;
        if (this.options.extensions?.block?.some((u) => (a = u.call({ lexer: this }, e, t)) ? (e = e.substring(a.raw.length), t.push(a), true) : false)) continue;
        if (a = this.tokenizer.space(e)) {
          e = e.substring(a.raw.length);
          let u = t.at(-1);
          a.raw.length === 1 && u !== void 0 ? u.raw += `
` : t.push(a);
          continue;
        }
        if (a = this.tokenizer.code(e)) {
          e = e.substring(a.raw.length);
          let u = t.at(-1);
          u?.type === "paragraph" || u?.type === "text" ? (u.raw += (u.raw.endsWith(`
`) ? "" : `
`) + a.raw, u.text += `
` + a.text, this.inlineQueue.at(-1).src = u.text) : t.push(a);
          continue;
        }
        if (a = this.tokenizer.fences(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        if (a = this.tokenizer.heading(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        if (a = this.tokenizer.hr(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        if (a = this.tokenizer.blockquote(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        if (a = this.tokenizer.list(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        if (a = this.tokenizer.html(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        if (a = this.tokenizer.def(e)) {
          e = e.substring(a.raw.length);
          let u = t.at(-1);
          u?.type === "paragraph" || u?.type === "text" ? (u.raw += (u.raw.endsWith(`
`) ? "" : `
`) + a.raw, u.text += `
` + a.raw, this.inlineQueue.at(-1).src = u.text) : (this.tokens.links[a.tag] || (this.tokens.links[a.tag] = { href: a.href, title: a.title }), t.push(a));
          continue;
        }
        if (a = this.tokenizer.table(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        if (a = this.tokenizer.lheading(e)) {
          e = e.substring(a.raw.length), t.push(a);
          continue;
        }
        let c = e;
        if (this.options.extensions?.startBlock) {
          let u = 1 / 0, d = e.slice(1), h;
          this.options.extensions.startBlock.forEach((p) => {
            h = p.call({ lexer: this }, d), typeof h == "number" && h >= 0 && (u = Math.min(u, h));
          }), u < 1 / 0 && u >= 0 && (c = e.substring(0, u + 1));
        }
        if (this.state.top && (a = this.tokenizer.paragraph(c))) {
          let u = t.at(-1);
          (n || u === o && i) && u?.type === "paragraph" ? (u.raw += (u.raw.endsWith(`
`) ? "" : `
`) + a.raw, u.text += `
` + a.text, this.inlineQueue.pop(), this.inlineQueue.at(-1).src = u.text, o = u) : (t.push(a), o = a), n = c.length !== e.length, e = e.substring(a.raw.length);
          continue;
        }
        if (a = this.tokenizer.text(e)) {
          e = e.substring(a.raw.length);
          let u = t.at(-1);
          u?.type === "text" ? (u.raw += (u.raw.endsWith(`
`) ? "" : `
`) + a.raw, u.text += `
` + a.text, this.inlineQueue.pop(), this.inlineQueue.at(-1).src = u.text) : t.push(a);
          continue;
        }
        if (e) {
          this.infiniteLoopError(e.charCodeAt(0));
          break;
        }
      }
      return this.state.top = true, this.state.lastToken = r, t;
    }
    inline(e, t = []) {
      return this.inlineQueue.push({ src: e, tokens: t }), t;
    }
    linkInText(e) {
      if (!e.includes("[")) return false;
      let t = this.tokenizer.rules.inline.link;
      for (let n of e.matchAll(this.tokenizer.rules.inline.blockSkip)) if (t.test(n[0]) && e.charAt(n.index - 1) !== "!") return true;
      for (let n of e.matchAll(this.tokenizer.rules.inline.reflinkSearch)) {
        let r = n[0], s = r.lastIndexOf("[");
        if (!(r.charAt(0) === "!" || !Object.hasOwn(this.tokens.links, W(r.slice(s + 1, -1)))) && !(s > 1 && this.linkInText(r.slice(1, s - 1)))) return true;
      }
      return false;
    }
    inlineTokens(e, t = []) {
      this.tokenizer.lexer = this;
      let n = this.state.linkParenPossible;
      this.state.linkParenPossible = e.includes(")");
      try {
        return this.#t(e, t);
      } finally {
        this.state.linkParenPossible = n;
      }
    }
    #t(e, t) {
      let n = e.includes("*") || e.includes("_") || e.includes("~"), r = n || this.options.hooks?.emStrongMask || this.tokenizer.emStrong !== _.prototype.emStrong || this.tokenizer.del !== _.prototype.del ? this.#r(e) : e;
      if (!n) return this.#e(e, r, t);
      qe(this.tokenizer, r);
      try {
        return this.#e(e, r, t);
      } finally {
        ve(this.tokenizer);
      }
    }
    #e(e, t, n) {
      let r = false, s = "", o = 1 / 0;
      for (; e; ) {
        if (e.length < o) o = e.length;
        else {
          this.infiniteLoopError(e.charCodeAt(0));
          break;
        }
        r || (s = ""), r = false;
        let i;
        if (this.options.extensions?.inline?.some((u) => (i = u.call({ lexer: this }, e, n)) ? (e = e.substring(i.raw.length), n.push(i), true) : false)) continue;
        if (i = this.tokenizer.escape(e)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (i = this.tokenizer.tag(e)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (i = this.tokenizer.link(e)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (i = this.tokenizer.reflink(e, this.tokens.links)) {
          e = e.substring(i.raw.length);
          let u = n.at(-1);
          i.type === "text" && u?.type === "text" ? (u.raw += i.raw, u.text += i.text) : n.push(i);
          continue;
        }
        let a = e[0];
        if (a === "*" || a === "_") {
          let u = t.length - e.length;
          if (oe(this.tokenizer, t, a) <= u) {
            let h = 1;
            for (; h < e.length && e.charCodeAt(h) === a.charCodeAt(0); ) h++;
            let p = e.substring(0, h), k = n.at(-1);
            k?.type === "text" && !k.escaped ? (k.raw += p, k.text += p) : n.push({ type: "text", raw: p, text: p, escaped: false }), e = e.substring(h), s = a, r = true;
            continue;
          }
        } else if (a === "~") {
          let u = t.length - e.length;
          if (ae(this.tokenizer, t) <= u) {
            let h = 1;
            for (; h < e.length && e.charCodeAt(h) === 126; ) h++;
            let p = e.substring(0, h), k = n.at(-1);
            k?.type === "text" && !k.escaped ? (k.raw += p, k.text += p) : n.push({ type: "text", raw: p, text: p, escaped: false }), e = e.substring(h), s = a, r = true;
            continue;
          }
        }
        if (i = this.tokenizer.emStrong(e, t, s)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (i = this.tokenizer.codespan(e)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (i = this.tokenizer.br(e)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (i = this.tokenizer.del(e, t, s)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (i = this.tokenizer.autolink(e)) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        if (!this.state.inLink && (i = this.tokenizer.url(e))) {
          e = e.substring(i.raw.length), n.push(i);
          continue;
        }
        let c = e;
        if (this.options.extensions?.startInline) {
          let u = 1 / 0, d = e.slice(1), h;
          this.options.extensions.startInline.forEach((p) => {
            h = p.call({ lexer: this }, d), typeof h == "number" && h >= 0 && (u = Math.min(u, h));
          }), u < 1 / 0 && u >= 0 && (c = e.substring(0, u + 1));
        }
        if (i = this.tokenizer.inlineText(c)) {
          e = e.substring(i.raw.length), i.raw.slice(-1) !== "_" && (s = i.raw.slice(-1)), r = true;
          let u = n.at(-1);
          u?.type === "text" ? (u.raw += i.raw, u.text += i.text) : n.push(i);
          continue;
        }
        if (e) {
          this.infiniteLoopError(e.charCodeAt(0));
          break;
        }
      }
      return n;
    }
    #n(e) {
      let { blockSkip: t, tag: n, autolink: r } = this.tokenizer.rules.inline, s = "", o = 0, i;
      for (t.lastIndex = 0; i = t.exec(e); ) {
        let a = i.index + (i[2] ? i[2].length : 0), c = i.index + i[0].length;
        if (e.charAt(a) === "<") {
          let u = e.slice(a), d = n.exec(u) || r.exec(u);
          if (!d) {
            t.lastIndex = a + 1;
            continue;
          }
          c = a + d[0].length, t.lastIndex = c;
        }
        s += e.slice(o, a) + "[" + "a".repeat(c - a - 2) + "]", o = c;
      }
      return s + e.slice(o);
    }
    #r(e) {
      let t = e;
      if (this.tokens.links && e.includes("[")) {
        let n = this.tokenizer.rules.inline.reflinkSearch, r = (s) => {
          let o = s.lastIndexOf("[");
          if (!Object.hasOwn(this.tokens.links, W(s.slice(o + 1, -1)))) return s;
          if (o > 1 && s.charAt(0) !== "!") {
            let i = s.slice(1, o - 1);
            if (this.linkInText(i)) return "[" + i.replace(n, r) + "][" + "a".repeat(s.length - o - 2) + "]";
          }
          return "[" + "a".repeat(s.length - 2) + "]";
        };
        t = t.replace(n, r);
      }
      return t = t.replace(this.tokenizer.rules.inline.anyPunctuationOutsideCode, (n, r, s) => s ? "+".repeat(n.length) : r ? r + n.slice(r.length, -r.length).replace(/`/g, "+") + r : n), t = this.#n(t), t = this.options.hooks?.emStrongMask?.call({ lexer: this }, t) ?? t, t;
    }
    infiniteLoopError(e) {
      let t = "Infinite loop on byte: " + e;
      if (this.options.silent) console.error(t);
      else throw new Error(t);
    }
  };
  var I = class {
    options;
    parser;
    constructor(e) {
      this.options = e || S;
    }
    space(e) {
      return "";
    }
    code({ text: e, lang: t, escaped: n }) {
      let r = (t || "").match(O.notSpaceStart)?.[0], s = e ? e.replace(O.endingNewline, "") + `
` : "";
      return r ? '<pre><code class="language-' + y(r) + '">' + (n ? s : y(s, true)) + `</code></pre>
` : "<pre><code>" + (n ? s : y(s, true)) + `</code></pre>
`;
    }
    blockquote({ tokens: e }) {
      return `<blockquote>
${this.parser.parse(e)}</blockquote>
`;
    }
    html({ text: e }) {
      return e;
    }
    def(e) {
      return "";
    }
    heading({ tokens: e, depth: t }) {
      return `<h${t}>${this.parser.parseInline(e)}</h${t}>
`;
    }
    hr(e) {
      return `<hr>
`;
    }
    list(e) {
      let t = e.ordered, n = e.start, r = "";
      for (let i = 0; i < e.items.length; i++) {
        let a = e.items[i];
        r += this.listitem(a);
      }
      let s = t ? "ol" : "ul", o = t && n !== 1 ? ' start="' + n + '"' : "";
      return "<" + s + o + `>
` + r + "</" + s + `>
`;
    }
    listitem(e) {
      return `<li>${this.parser.parse(e.tokens)}</li>
`;
    }
    checkbox({ checked: e }) {
      return "<input " + (e ? 'checked="" ' : "") + 'disabled="" type="checkbox"> ';
    }
    paragraph({ tokens: e }) {
      return `<p>${this.parser.parseInline(e)}</p>
`;
    }
    table(e) {
      let t = "", n = "";
      for (let s = 0; s < e.header.length; s++) n += this.tablecell(e.header[s]);
      t += this.tablerow({ text: n });
      let r = "";
      for (let s = 0; s < e.rows.length; s++) {
        let o = e.rows[s];
        n = "";
        for (let i = 0; i < o.length; i++) n += this.tablecell(o[i]);
        r += this.tablerow({ text: n });
      }
      return r && (r = `<tbody>${r}</tbody>`), `<table>
<thead>
` + t + `</thead>
` + r + `</table>
`;
    }
    tablerow({ text: e }) {
      return `<tr>
${e}</tr>
`;
    }
    tablecell(e) {
      let t = this.parser.parseInline(e.tokens), n = e.header ? "th" : "td";
      return (e.align ? `<${n} align="${e.align}">` : `<${n}>`) + t + `</${n}>
`;
    }
    strong({ tokens: e }) {
      return `<strong>${this.parser.parseInline(e)}</strong>`;
    }
    em({ tokens: e }) {
      return `<em>${this.parser.parseInline(e)}</em>`;
    }
    codespan({ text: e }) {
      return `<code>${y(e, true)}</code>`;
    }
    br(e) {
      return "<br>";
    }
    del({ tokens: e }) {
      return `<del>${this.parser.parseInline(e)}</del>`;
    }
    link({ href: e, title: t, text: n, tokens: r, autolink: s }) {
      let o = s ? y(n, true) : this.parser.parseInline(r), i = xe(e);
      if (i === null) return o;
      e = y(i, s);
      let a = '<a href="' + e + '"';
      return t && (a += ' title="' + y(t) + '"'), a += ">" + o + "</a>", a;
    }
    image({ href: e, title: t, text: n, tokens: r }) {
      r && (n = this.parser.parseInline(r, this.parser.textRenderer));
      let s = xe(e);
      if (s === null) return y(n);
      e = s;
      let o = `<img src="${y(e)}" alt="${y(n)}"`;
      return t && (o += ` title="${y(t)}"`), o += ">", o;
    }
    text(e) {
      return "tokens" in e && e.tokens ? this.parser.parseInline(e.tokens) : "escaped" in e && e.escaped ? e.text : y(e.text);
    }
  };
  var z = class {
    parser;
    strong({ text: e, tokens: t }) {
      return t ? this.parser.parseInline(t, this) : e;
    }
    em({ text: e, tokens: t }) {
      return t ? this.parser.parseInline(t, this) : e;
    }
    codespan({ text: e }) {
      return e;
    }
    del({ text: e, tokens: t }) {
      return t ? this.parser.parseInline(t, this) : e;
    }
    html({ text: e }) {
      return e;
    }
    text({ text: e }) {
      return e;
    }
    link({ text: e, tokens: t }) {
      return t ? this.parser.parseInline(t, this) : e;
    }
    image({ text: e, tokens: t }) {
      return t ? this.parser.parseInline(t, this) : e;
    }
    br() {
      return `
`;
    }
    checkbox({ raw: e }) {
      return e;
    }
  };
  var P = class l2 {
    options;
    renderer;
    textRenderer;
    constructor(e) {
      this.options = e || S, this.options.renderer = this.options.renderer || new I(), this.renderer = this.options.renderer, this.renderer.options = this.options, this.renderer.parser = this, this.textRenderer = new z(), this.textRenderer.parser = this;
    }
    static parse(e, t) {
      return new l2(t).parse(e);
    }
    static parseInline(e, t) {
      return new l2(t).parseInline(e);
    }
    parse(e) {
      this.renderer.parser = this;
      let t = "";
      for (let n = 0; n < e.length; n++) {
        let r = e[n];
        if (this.options.extensions?.renderers?.[r.type]) {
          let o = r, i = this.options.extensions.renderers[o.type].call({ parser: this }, o);
          if (i !== false || !["space", "hr", "heading", "code", "table", "blockquote", "list", "checkbox", "html", "def", "paragraph", "text"].includes(o.type)) {
            t += i === false ? "" : i ?? "";
            continue;
          }
        }
        let s = r;
        switch (s.type) {
          case "space": {
            t += this.renderer.space(s);
            break;
          }
          case "hr": {
            t += this.renderer.hr(s);
            break;
          }
          case "heading": {
            t += this.renderer.heading(s);
            break;
          }
          case "code": {
            t += this.renderer.code(s);
            break;
          }
          case "table": {
            t += this.renderer.table(s);
            break;
          }
          case "blockquote": {
            t += this.renderer.blockquote(s);
            break;
          }
          case "list": {
            t += this.renderer.list(s);
            break;
          }
          case "checkbox": {
            t += this.renderer.checkbox(s);
            break;
          }
          case "html": {
            t += this.renderer.html(s);
            break;
          }
          case "def": {
            t += this.renderer.def(s);
            break;
          }
          case "paragraph": {
            t += this.renderer.paragraph(s);
            break;
          }
          case "text": {
            t += this.renderer.text(s);
            break;
          }
          default: {
            let o = 'Token with "' + s.type + '" type was not found.';
            if (this.options.silent) return console.error(o), "";
            throw new Error(o);
          }
        }
      }
      return t;
    }
    parseInline(e, t = this.renderer) {
      this.renderer.parser = this;
      let n = "";
      for (let r = 0; r < e.length; r++) {
        let s = e[r];
        if (this.options.extensions?.renderers?.[s.type]) {
          let i = this.options.extensions.renderers[s.type].call({ parser: this }, s);
          if (i !== false || !["escape", "html", "link", "image", "checkbox", "strong", "em", "codespan", "br", "del", "text"].includes(s.type)) {
            n += i === false ? "" : i ?? "";
            continue;
          }
        }
        let o = s;
        switch (o.type) {
          case "escape": {
            n += t.text(o);
            break;
          }
          case "html": {
            n += t.html(o);
            break;
          }
          case "link": {
            n += t.link(o);
            break;
          }
          case "image": {
            n += t.image(o);
            break;
          }
          case "checkbox": {
            n += t.checkbox(o);
            break;
          }
          case "strong": {
            n += t.strong(o);
            break;
          }
          case "em": {
            n += t.em(o);
            break;
          }
          case "codespan": {
            n += t.codespan(o);
            break;
          }
          case "br": {
            n += t.br(o);
            break;
          }
          case "del": {
            n += t.del(o);
            break;
          }
          case "text": {
            n += t.text(o);
            break;
          }
          default: {
            let i = 'Token with "' + o.type + '" type was not found.';
            if (this.options.silent) return console.error(i), "";
            throw new Error(i);
          }
        }
      }
      return n;
    }
  };
  var A = class {
    options;
    block;
    constructor(e) {
      this.options = e || S;
    }
    static passThroughHooks = /* @__PURE__ */ new Set(["preprocess", "postprocess", "processAllTokens", "emStrongMask"]);
    static passThroughHooksRespectAsync = /* @__PURE__ */ new Set(["preprocess", "postprocess", "processAllTokens"]);
    preprocess(e) {
      return e;
    }
    postprocess(e) {
      return e;
    }
    processAllTokens(e) {
      return e;
    }
    emStrongMask(e) {
      return e;
    }
    provideLexer(e = this.block) {
      return e ? w.lex : w.lexInline;
    }
    provideParser(e = this.block) {
      return e ? P.parse : P.parseInline;
    }
  };
  function M(l3, e) {
    if (Array.isArray(e)) for (let t = 0; t < e.length; t++) l3.push(e[t]);
    else l3.push(e);
  }
  var ne = class {
    defaults = G();
    options = this.setOptions;
    parse = this.parseMarkdown(true);
    parseInline = this.parseMarkdown(false);
    Parser = P;
    Renderer = I;
    TextRenderer = z;
    Lexer = w;
    Tokenizer = _;
    Hooks = A;
    constructor(...e) {
      this.use(...e);
    }
    walkTokens(e, t) {
      let n = [];
      for (let r of e) switch (M(n, t.call(this, r)), r.type) {
        case "table": {
          let s = r;
          for (let o of s.header) M(n, this.walkTokens(o.tokens, t));
          for (let o of s.rows) for (let i of o) M(n, this.walkTokens(i.tokens, t));
          break;
        }
        case "list": {
          let s = r;
          M(n, this.walkTokens(s.items, t));
          break;
        }
        default: {
          let s = r;
          this.defaults.extensions?.childTokens?.[s.type] ? this.defaults.extensions.childTokens[s.type].forEach((o) => {
            let i = s[o].flat(1 / 0);
            M(n, this.walkTokens(i, t));
          }) : s.tokens && M(n, this.walkTokens(s.tokens, t));
        }
      }
      return n;
    }
    use(...e) {
      let t = this.defaults.extensions || { renderers: /* @__PURE__ */ Object.create(null), childTokens: /* @__PURE__ */ Object.create(null) };
      return e.forEach((n) => {
        let r = { ...n };
        if (r.async = this.defaults.async || r.async || false, n.extensions && (n.extensions.forEach((s) => {
          if (!s.name) throw new Error("extension name required");
          if ("renderer" in s) {
            let o = t.renderers[s.name];
            o ? t.renderers[s.name] = function(...i) {
              let a = s.renderer.apply(this, i);
              return a === false && (a = o.apply(this, i)), a;
            } : t.renderers[s.name] = s.renderer;
          }
          if ("tokenizer" in s) {
            if (!s.level || s.level !== "block" && s.level !== "inline") throw new Error("extension level must be 'block' or 'inline'");
            let o = t[s.level];
            o ? o.unshift(s.tokenizer) : t[s.level] = [s.tokenizer], s.start && (s.level === "block" ? t.startBlock ? t.startBlock.push(s.start) : t.startBlock = [s.start] : s.level === "inline" && (t.startInline ? t.startInline.push(s.start) : t.startInline = [s.start]));
          }
          "childTokens" in s && s.childTokens && (t.childTokens[s.name] = s.childTokens);
        }), r.extensions = t), n.renderer) {
          let s = this.defaults.renderer || new I(this.defaults);
          for (let o in n.renderer) {
            if (!(o in s)) throw new Error(`renderer '${o}' does not exist`);
            if (["options", "parser"].includes(o)) continue;
            let i = o, a = n.renderer[i], c = s[i];
            s[i] = (...u) => {
              let d = a.apply(s, u);
              return d === false && (d = c.apply(s, u)), d === false ? "" : d ?? "";
            };
          }
          r.renderer = s;
        }
        if (n.tokenizer) {
          let s = this.defaults.tokenizer || new _(this.defaults);
          for (let o in n.tokenizer) {
            if (!(o in s)) throw new Error(`tokenizer '${o}' does not exist`);
            if (["options", "rules", "lexer"].includes(o)) continue;
            let i = o, a = n.tokenizer[i], c = s[i];
            s[i] = (...u) => {
              let d = a.apply(s, u);
              return d === false && (d = c.apply(s, u)), d;
            };
          }
          r.tokenizer = s;
        }
        if (n.hooks) {
          let s = this.defaults.hooks || new A();
          for (let o in n.hooks) {
            if (!(o in s)) throw new Error(`hook '${o}' does not exist`);
            if (["options", "block"].includes(o)) continue;
            let i = o, a = n.hooks[i], c = s[i];
            A.passThroughHooks.has(o) ? s[i] = (u) => {
              if (s.options.async && A.passThroughHooksRespectAsync.has(o)) return (async () => {
                let h = await a.call(s, u);
                return c.call(s, h);
              })();
              let d = a.call(s, u);
              return c.call(s, d);
            } : s[i] = (...u) => {
              if (s.options.async) return (async () => {
                let h = await a.apply(s, u);
                return h === false && (h = await c.apply(s, u)), h;
              })();
              let d = a.apply(s, u);
              return d === false && (d = c.apply(s, u)), d;
            };
          }
          r.hooks = s;
        }
        if (n.walkTokens) {
          let s = this.defaults.walkTokens, o = n.walkTokens;
          r.walkTokens = function(i) {
            let a = [];
            return M(a, o.call(this, i)), s && M(a, s.call(this, i)), a;
          };
        }
        this.defaults = { ...this.defaults, ...r };
      }), this;
    }
    setOptions(e) {
      return this.defaults = { ...this.defaults, ...e }, this;
    }
    lexer(e, t) {
      return w.lex(e, t ?? this.defaults);
    }
    parser(e, t) {
      return P.parse(e, t ?? this.defaults);
    }
    parseMarkdown(e) {
      return (n, r) => {
        let s = { ...r }, o = { ...this.defaults, ...s }, i = this.onError(!!o.silent, !!o.async);
        if (this.defaults.async === true && s.async === false) return i(new Error("marked(): The async option was set to true by an extension. Remove async: false from the parse options object to return a Promise."));
        if (typeof n > "u" || n === null) return i(new Error("marked(): input parameter is undefined or null"));
        if (typeof n != "string") return i(new Error("marked(): input parameter is of type " + Object.prototype.toString.call(n) + ", string expected"));
        if (o.hooks && (o.hooks.options = o, o.hooks.block = e), o.async) return (async () => {
          let a = o.hooks ? await o.hooks.preprocess(n) : n, u = await (o.hooks ? await o.hooks.provideLexer(e) : e ? w.lex : w.lexInline)(a, o), d = o.hooks ? await o.hooks.processAllTokens(u) : u;
          o.walkTokens && await Promise.all(this.walkTokens(d, o.walkTokens));
          let p = await (o.hooks ? await o.hooks.provideParser(e) : e ? P.parse : P.parseInline)(d, o);
          return o.hooks ? await o.hooks.postprocess(p) : p;
        })().catch(i);
        try {
          o.hooks && (n = o.hooks.preprocess(n));
          let c = (o.hooks ? o.hooks.provideLexer(e) : e ? w.lex : w.lexInline)(n, o);
          o.hooks && (c = o.hooks.processAllTokens(c)), o.walkTokens && this.walkTokens(c, o.walkTokens);
          let d = (o.hooks ? o.hooks.provideParser(e) : e ? P.parse : P.parseInline)(c, o);
          return o.hooks && (d = o.hooks.postprocess(d)), d;
        } catch (a) {
          return i(a);
        }
      };
    }
    onError(e, t) {
      return (n) => {
        if (n.message += `
Please report this to https://github.com/markedjs/marked.`, e) {
          let r = "<p>An error occurred:</p><pre>" + y(n.message + "", true) + "</pre>";
          return t ? Promise.resolve(r) : r;
        }
        if (t) return Promise.reject(n);
        throw n;
      };
    }
  };
  var v = new ne();
  function x(l3, e) {
    return v.parse(l3, e);
  }
  x.options = x.setOptions = function(l3) {
    return v.setOptions(l3), x.defaults = v.defaults, ue(x.defaults), x;
  };
  x.getDefaults = G;
  x.defaults = S;
  function jt(...l3) {
    return v.use(...l3), x.defaults = v.defaults, ue(x.defaults), x;
  }
  x.use = jt;
  x.walkTokens = function(l3, e) {
    return v.walkTokens(l3, e);
  };
  x.parseInline = v.parseInline;
  x.Parser = P;
  x.parser = P.parse;
  x.Renderer = I;
  x.TextRenderer = z;
  x.Lexer = w;
  x.lexer = w.lex;
  x.Tokenizer = _;
  x.Hooks = A;
  x.parse = x;
  var En = x.options;
  var zn = x.setOptions;
  var Mn = x.walkTokens;
  var Bn = x.parseInline;
  var qn = P.parse;
  var vn = w.lex;

  // src/core/card.ts
  var TAGS = [
    "a",
    "b",
    "blockquote",
    "br",
    "caption",
    "code",
    "del",
    "details",
    "div",
    "em",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "hr",
    "i",
    "img",
    "kbd",
    "li",
    "ol",
    "p",
    "pre",
    "s",
    "span",
    "strong",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "tfoot",
    "th",
    "thead",
    "tr",
    "ul"
  ];
  var ATTRIBUTES = ["align", "alt", "colspan", "height", "href", "rowspan", "src", "start", "title", "width"];
  var SIDEWAYS = "Scroll sideways for more";
  var BASE = "http://page.invalid/config/";
  var LINK_SCHEMES = /* @__PURE__ */ new Set(["http:", "https:", "mailto:"]);
  function withoutFrontMatter(text8) {
    const body = text8.startsWith("\uFEFF") ? text8.slice(1) : text8;
    const lines2 = body.split("\n");
    if (lines2[0]?.trimEnd() !== "---") {
      return body;
    }
    const end = lines2.findIndex((line3, at3) => at3 > 0 && line3.trimEnd() === "---");
    return end === -1 ? body : lines2.slice(end + 1).join("\n");
  }
  function markdownToHtml(markdown) {
    return new ne({ gfm: true, breaks: false }).parse(markdown, { async: false });
  }
  function resolved2(address2, page = BASE) {
    try {
      return new URL(address2, page);
    } catch {
      return null;
    }
  }
  function pageAddress(page) {
    const url = resolved2(page);
    return url !== null && url.origin !== "null" ? url : new URL(BASE);
  }
  function readAddress(href) {
    return href.replace(/[\t\n\r]/g, "").replace(/^[\u0000- ]+|[\u0000- ]+$/g, "");
  }
  function anchorInText(href) {
    const read2 = readAddress(href);
    return read2.startsWith("#") && read2.length > 1 && read2[1] !== "/";
  }
  function linkAllowed(href, page = BASE) {
    if (anchorInText(href)) {
      return true;
    }
    const base = pageAddress(page);
    const url = resolved2(href, base.href);
    return url !== null && LINK_SCHEMES.has(url.protocol) && url.origin !== base.origin && !loopback(url.hostname);
  }
  function loopback(host) {
    const name = host.toLowerCase();
    return name === "localhost" || name.endsWith(".localhost") || /^127\.\d+\.\d+\.\d+$/.test(name) || name === "[::1]" || /^\[::ffff:7f[0-9a-f]{2}:[0-9a-f]{1,4}\]$/.test(name);
  }
  function pictureAllowed(src) {
    return resolved2(src)?.protocol === "https:";
  }
  function finish(node, page) {
    const tag = node.tagName.toLowerCase();
    if (tag === "a") {
      const href = node.getAttribute("href");
      if (href !== null && !linkAllowed(href, page)) {
        node.removeAttribute("href");
      }
      if (href !== null && anchorInText(href)) {
        node.removeAttribute("target");
      } else {
        node.setAttribute("target", "_blank");
      }
      node.setAttribute("rel", "noopener noreferrer");
    } else if (tag === "img") {
      const src = node.getAttribute("src");
      if (src !== null && !pictureAllowed(src)) {
        node.removeAttribute("src");
      }
      node.setAttribute("referrerpolicy", "no-referrer");
    }
  }
  function makeCleaner(window2, page) {
    const purify = purify_default(window2);
    if (!purify.isSupported) {
      return null;
    }
    purify.addHook("afterSanitizeAttributes", (node) => finish(node, page));
    return (html2) => purify.sanitize(html2, {
      ALLOWED_TAGS: [...TAGS],
      ALLOWED_ATTR: [...ATTRIBUTES],
      ALLOW_DATA_ATTR: false,
      ALLOW_ARIA_ATTR: false,
      ALLOW_UNKNOWN_PROTOCOLS: false,
      ALLOW_SELF_CLOSE_IN_ATTR: false,
      SAFE_FOR_TEMPLATES: false,
      WHOLE_DOCUMENT: false,
      RETURN_DOM_FRAGMENT: true
    });
  }
  function cleanCard(markdown, clean) {
    try {
      return clean(markdownToHtml(withoutFrontMatter(markdown)));
    } catch {
      return null;
    }
  }
  function wrapWide(card3) {
    const document2 = card3.ownerDocument;
    if (document2 === null) {
      return [];
    }
    const wrapped = [];
    for (const wide of Array.from(card3.querySelectorAll("table, pre"))) {
      if (wide.parentElement?.closest("table, pre") != null || wide.parentNode === null) {
        continue;
      }
      const hint = document2.createElement("p");
      hint.className = "rv-card-hint";
      hint.textContent = SIDEWAYS;
      hint.hidden = true;
      const box = document2.createElement("div");
      box.className = "rv-card-wide";
      wide.parentNode.insertBefore(hint, wide);
      wide.parentNode.insertBefore(box, wide);
      box.append(wide);
      wrapped.push({ box, hint });
    }
    return wrapped;
  }

  // src/core/card-anchors.ts
  function headingName(text8) {
    return text8.trim().toLowerCase().replace(/[^\p{L}\p{M}\p{N}\p{Pc} -]/gu, "").replace(/ /g, "-");
  }
  function headingNames(card3) {
    const names = /* @__PURE__ */ new Map();
    for (const heading2 of Array.from(card3.querySelectorAll("h1, h2, h3, h4, h5, h6"))) {
      const base = headingName(heading2.textContent ?? "");
      let name = base;
      for (let repeat2 = 1; names.has(name); repeat2 += 1) {
        name = `${base}-${repeat2}`;
      }
      names.set(name, heading2);
    }
    return names;
  }
  function anchorTarget(card3, href) {
    if (!anchorInText(href)) {
      return null;
    }
    const fragment = readAddress(href).slice(1);
    let name = fragment;
    try {
      name = decodeURIComponent(fragment);
    } catch {
    }
    const names = headingNames(card3);
    return names.get(name) ?? names.get(name.toLowerCase()) ?? null;
  }
  function followAnchors(body) {
    body.addEventListener("click", (event) => {
      const clicked = event.target;
      const link = clicked?.closest?.("a[href]");
      const href = link?.getAttribute("href");
      if (link == null || href == null || !body.contains(link) || !anchorInText(href)) {
        return;
      }
      event.preventDefault();
      anchorTarget(body, href)?.scrollIntoView({ block: "start" });
    });
  }

  // src/screens/discover/draw-card.ts
  function drawCard() {
    const part2 = element("section", "rv-card-part");
    part2.hidden = true;
    const title = element("h3", "rv-q-title rv-card-title", "README");
    const body = element("div", "rv-card");
    followAnchors(body);
    part2.append(title, body);
    let shown3 = null;
    let cleaner;
    let watcher;
    const unwatch = () => {
      watcher?.disconnect();
      watcher = void 0;
    };
    return {
      element: part2,
      show(markdown) {
        if (markdown === shown3) {
          return;
        }
        shown3 = markdown;
        unwatch();
        cleaner ??= makeCleaner(window, window.location.href);
        const card3 = markdown === null || cleaner === null ? null : cleanCard(markdown, cleaner);
        if (card3 === null) {
          body.replaceChildren();
          part2.hidden = true;
          return;
        }
        const wide = wrapWide(card3);
        body.replaceChildren(card3);
        part2.hidden = false;
        const measure = () => {
          for (const { box, hint } of wide) {
            hint.hidden = box.scrollWidth <= box.clientWidth + 1;
          }
        };
        if (wide.length > 0) {
          watcher = new ResizeObserver(measure);
          for (const { box } of wide) {
            watcher.observe(box);
          }
        }
      },
      stop: unwatch
    };
  }

  // src/services/discover-pictures.ts
  var failed = /* @__PURE__ */ new Set();
  function markPictureFailed(owner) {
    failed.add(owner);
  }
  function failedPictures() {
    return failed;
  }

  // src/screens/discover/draw-list.ts
  function avatar(owner, size3, className) {
    const box = element("span", className);
    const image = element("img", "rv-disc-avatar");
    image.alt = "";
    image.width = size3;
    image.height = size3;
    image.loading = "lazy";
    image.referrerPolicy = "no-referrer";
    const source = pictureSource(owner, failedPictures());
    if (source === OWN_MARK) {
      box.classList.add("rv-disc-own");
    } else {
      image.addEventListener(
        "error",
        () => {
          markPictureFailed(owner);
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
  function rowElement(row3, mark2, choose2) {
    const item2 = element("li", row3.selected ? "rv-disc-row rv-selected" : "rv-disc-row");
    const pick2 = element("button", "rv-disc-pick");
    pick2.type = "button";
    if (row3.selected) {
      pick2.setAttribute("aria-current", "true");
    }
    pick2.addEventListener("click", () => choose2(row3.id));
    const name = element("span", "rv-disc-name");
    const title = element("span", "rv-disc-title", row3.text);
    if (row3.text !== row3.name) {
      title.title = row3.name;
    }
    name.append(title);
    if (row3.downloaded) {
      name.append(element("span", "rv-disc-have", "✓ Downloaded"));
    }
    const meta = element("span", "rv-disc-meta");
    meta.append(name, element("span", "rv-disc-owner", row3.owner));
    const stats = element("span", "rv-disc-stats");
    const counts = element("span", "rv-disc-counts");
    if (row3.likes !== null) {
      counts.append(element("span", "rv-disc-likes", `♥ ${row3.likes}`));
    }
    if (row3.downloads !== null) {
      counts.append(element("span", "rv-disc-downloads", `↓ ${row3.downloads}`));
    }
    stats.append(counts, element("span", "rv-disc-updated", row3.updated ?? ""));
    pick2.append(mark2, meta, stats);
    item2.append(pick2);
    return item2;
  }
  function drawList(host, choose2) {
    const head2 = element("div", "rv-disc-head");
    head2.setAttribute("role", "status");
    const rows3 = element("ul", "rv-disc-rows");
    const note = element("p", "rv-disc-empty");
    host.append(head2, rows3, note);
    let drawn = "";
    const marks2 = /* @__PURE__ */ new Map();
    const markOf2 = (row3) => {
      const known = marks2.get(row3.id);
      if (known !== void 0) {
        return known;
      }
      const made2 = avatar(row3.owner, 40, "rv-disc-mark");
      marks2.set(row3.id, made2);
      return made2;
    };
    return (view) => {
      if (head2.textContent !== view.head) {
        head2.textContent = view.head;
      }
      const shown3 = view.list.kind === "rows" ? view.list.rows : [];
      note.hidden = view.list.kind !== "note";
      note.textContent = view.list.kind === "note" ? view.list.text : "";
      head2.hidden = view.list.kind === "note";
      const text8 = JSON.stringify(shown3);
      if (text8 !== drawn) {
        drawn = text8;
        const ids = new Set(shown3.map((row3) => row3.id));
        for (const id of [...marks2.keys()].filter((one) => !ids.has(one))) {
          marks2.delete(id);
        }
        rows3.replaceChildren(...shown3.map((row3) => rowElement(row3, markOf2(row3), choose2)));
      }
    };
  }

  // src/screens/discover/draw-details.ts
  var NOTES = {
    loading: "Loading quant sizes…",
    none: "No GGUF files listed in this repo.",
    failed: "Could not load quant sizes for this repo."
  };
  function text6(shown3, words) {
    if (shown3.textContent !== words) {
      shown3.textContent = words;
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
    const button14 = element("button", "rv-q-download", "↓ Download");
    button14.type = "button";
    button14.disabled = action.busy;
    button14.addEventListener("click", () => act.download(source));
    return button14;
  }
  function versionRow(row3, act) {
    const made2 = element("div", "rv-q-row");
    const name = element("span", "rv-q-name");
    const size3 = element("span", "rv-q-size");
    const fit = element("span", "rv-q-fit");
    const cell2 = element("span", "rv-q-action");
    made2.append(name, size3, fit, cell2);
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
      text6(size3, next.size);
      fit.hidden = next.fit === null;
      text6(fit, next.fit?.label ?? "");
      fit.className = next.fit === null ? "rv-q-fit" : `rv-q-fit rv-q-fit-${next.fit.tone}`;
      const action = next.action;
      const bar = cell2.querySelector("progress");
      const pct = cell2.querySelector(".rv-q-pct");
      const progressKey = action.kind === "progress" ? `progress ${action.cancel} ${action.cancelling}` : "";
      if (action.kind === "progress" && actionShown === progressKey && bar !== null && pct !== null) {
        bar.value = action.percent;
        text6(pct, `${action.percent}%`);
      } else {
        const actionText = action.kind === "progress" ? progressKey : JSON.stringify(action);
        if (actionText !== actionShown) {
          actionShown = actionText;
          cell2.replaceChildren(actionContents(action, next.source, act));
        }
      }
    };
    set(row3);
    return { element: made2, set };
  }
  function drawDetails(host, act) {
    let repo = null;
    let headShown = "";
    const head2 = element("div", "rv-disc-d-head");
    const specs = element("div", "rv-disc-specs");
    const tags = element("div", "rv-disc-tags");
    const section = element("h3", "rv-q-title");
    const hiddenNote = element("span", "rv-q-hidden");
    const note = element("p", "rv-disc-note");
    const table2 = element("div", "rv-q-table");
    const card3 = drawCard();
    const rows3 = /* @__PURE__ */ new Map();
    const tableHead = element("div", "rv-q-row rv-q-head");
    for (const label of ["Quant", "Size", "Fit", "Actions"]) {
      tableHead.append(element("span", "", label));
    }
    const showVersions = (versions) => {
      note.hidden = versions.kind === "table";
      table2.hidden = versions.kind !== "table";
      section.hidden = versions.kind !== "table";
      if (versions.kind !== "table") {
        text6(note, NOTES[versions.kind]);
        return;
      }
      hiddenNote.hidden = versions.hidden === 0;
      text6(hiddenNote, versions.hidden === 0 ? "" : `${versions.hidden} too large, hidden`);
      const elements = [tableHead];
      const keep = /* @__PURE__ */ new Set();
      for (const row3 of versions.rows) {
        keep.add(row3.source);
        const known = rows3.get(row3.source);
        if (known === void 0) {
          const made2 = versionRow(row3, act);
          rows3.set(row3.source, made2);
          elements.push(made2.element);
        } else {
          known.set(row3);
          elements.push(known.element);
        }
      }
      for (const source of [...rows3.keys()].filter((one) => !keep.has(one))) {
        rows3.delete(source);
      }
      if (elements.some((one, index) => table2.children[index] !== one) || table2.children.length !== elements.length) {
        table2.replaceChildren(...elements);
      }
    };
    const show2 = (view) => {
      if (view === null) {
        repo = null;
        card3.show(null);
        host.replaceChildren();
        return;
      }
      if (view.id !== repo) {
        repo = view.id;
        rows3.clear();
        table2.replaceChildren();
        const names = element("div", "rv-disc-d-names");
        names.append(element("h2", "rv-disc-d-title", view.name), element("div", "rv-disc-d-owner", view.owner));
        head2.replaceChildren(avatar(view.owner, 46, "rv-disc-d-mark"), names);
        section.replaceChildren("Available GGUF quantizations", hiddenNote);
        host.replaceChildren(head2, specs, tags, section, note, table2, card3.element);
        headShown = "";
      }
      const headText3 = JSON.stringify([view.downloaded, view.downloads, view.likes, view.updated, view.tags]);
      if (headText3 !== headShown) {
        headShown = headText3;
        const shown3 = [];
        if (view.downloaded) {
          shown3.push(element("span", "rv-disc-spec rv-disc-spec-have", "✓ Already downloaded"));
        }
        for (const [value, words] of [
          [view.downloads, " downloads"],
          [view.likes, " likes"]
        ]) {
          if (value !== null) {
            const spec = element("span", "rv-disc-spec");
            spec.append(element("b", "", value), words);
            shown3.push(spec);
          }
        }
        if (view.updated !== null) {
          const spec = element("span", "rv-disc-spec", "updated ");
          spec.append(element("b", "", view.updated));
          shown3.push(spec);
        }
        specs.replaceChildren(...shown3);
        tags.replaceChildren(...view.tags.map((tag) => element("span", "rv-disc-tag", tag)));
        tags.hidden = view.tags.length === 0;
      }
      showVersions(view.versions);
      card3.show(view.card);
    };
    return { show: show2, stop: card3.stop };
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
  async function readme(path) {
    const answer = await send("GET", path, null);
    if (answer !== void 0 && (answer.status === 0 || answer.status === 401)) {
      report(answer);
      return null;
    }
    return answer?.status === 200 ? answer.body : null;
  }
  var repoPath = (owner, name) => `/admin/hf/model/${encodeURIComponent(owner)}/${encodeURIComponent(name)}`;
  function select(className, label, options) {
    const made2 = element("select", className);
    made2.setAttribute("aria-label", label);
    for (const option of options) {
      const item2 = element("option", "", option.label);
      item2.value = option.value;
      item2.disabled = option.disabled === true;
      made2.append(item2);
    }
    return made2;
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
    for (const label of [ALL, ...CHIPS.map((chip3) => chip3.label)]) {
      const chip3 = element("button", "rv-disc-chip", label);
      chip3.type = "button";
      chip3.addEventListener("click", () => act()?.chip(label));
      buttons.set(label, chip3);
      chips.append(chip3);
    }
    sub.append(format, sort, fits, chips);
    host.append(top, sub);
    return (view) => {
      sort.value = view.sort;
      fits.classList.toggle("rv-on", view.fitsOnly);
      fits.setAttribute("aria-pressed", String(view.fitsOnly));
      for (const [label, chip3] of buttons) {
        const on = label === ALL ? view.chips.length === 0 : view.chips.includes(label);
        chip3.classList.toggle("rv-on", on);
        chip3.setAttribute("aria-pressed", String(on));
      }
    };
  }
  function draw9(host) {
    const top = element("div", "rv-disc-controls");
    const list2 = element("div", "rv-disc-list");
    list2.setAttribute("aria-label", "Hugging Face models");
    const details2 = element("div", "rv-disc-details");
    const split = element("div", "rv-disc-split");
    split.append(list2, details2);
    host.append(top, split);
    let screen;
    const showControls = controls(top, () => screen);
    const showList = drawList(list2, (id) => screen?.choose(id));
    const showDetails = drawDetails(details2, {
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
        readme: (owner, name) => readme(`${repoPath(owner, name)}/readme`),
        later(run, ms) {
          const timer = setTimeout(run, ms);
          return () => clearTimeout(timer);
        }
      },
      (view) => {
        showControls(view);
        showList(view);
        showDetails.show(view.details);
      }
    );
    const cleanup = makeCleanup();
    cleanup.add(showDetails.stop);
    cleanup.add(() => screen?.stop());
    return cleanup.run;
  }

  // src/screens/discover/register.ts
  registerScreen({
    hash: "#/discover",
    title: "Add a model",
    back: "#/local",
    modes: ["browser", "panel"],
    render: draw9
  });

  // src/services/loads.ts
  var PROGRESS_EVERY_MS = 700;
  var REFRESH_WAIT_MS = 1e4;
  var ACTIVE = /* @__PURE__ */ new Set(["loading", "downloading"]);
  function readProgress(value) {
    if (value === null || typeof value !== "object" || Array.isArray(value)) {
      return void 0;
    }
    const reply = loose(value);
    const phase = reply.phase;
    const fraction = reply.fraction;
    const error = reply.error;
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
    const evicted = loose(value).evicted;
    return Array.isArray(evicted) ? evicted.filter((name) => typeof name === "string" && name !== "") : [];
  }
  function readFreed(value) {
    const freed = loose(value).freed_bytes;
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
      return typeof at(at(JSON.parse(answer.body), "error"), "message") === "string";
    } catch {
      return false;
    }
  }
  function gaveUp(answer) {
    return answer !== void 0 && (answer.status === 0 || answer.status >= 500 && !isEnvelope(answer));
  }
  function loadsStore(deps) {
    let pending2 = {};
    let watching = false;
    const jobs = /* @__PURE__ */ new Map();
    const followers = /* @__PURE__ */ new Map();
    const made2 = makeStore({}, () => {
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
      const next = { ...pending2 };
      if (one === void 0) {
        delete next[name];
      } else {
        next[name] = one;
      }
      pending2 = next;
      made2.set(pending2);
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
      const now = pending2[name];
      if (read2 === void 0 || now?.kind !== "load") {
        return;
      }
      put(name, { ...now, progress: shownProgress(now.progress, read2) });
      job.seenActive ||= ACTIVE.has(read2.phase);
      if (!job.gaveUp) {
        return;
      }
      if (read2.phase === "ready") {
        if (job.seenActive) {
          deps.loaded(name);
        }
        job.end();
      } else if ((read2.phase === "failed" || read2.phase === "unloaded") && job.seenActive) {
        if (read2.phase === "failed" && read2.error !== null) {
          deps.notify("error", read2.error, deps.failedLoad(name, read2.error));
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
      ...made2.store,
      async load(name) {
        if (pending2[name] !== void 0) {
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
            const refusal = readRefusal(answer);
            if (refusal?.code === "model_load_failed") {
              deps.notify("error", refusal.message, deps.failedLoad(name, refusal.message));
            }
            const evicted = readEvicted(deps.report(answer));
            if (answer !== void 0 && answer.status >= 200 && answer.status < 300) {
              deps.loaded(name);
            }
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
        const now = pending2[name];
        if (now?.kind === "load") {
          if (now.cancelling) {
            return;
          }
          put(name, { ...now, cancelling: true });
          deps.report(await deps.send("POST", "/admin/unload-model", body(name)));
          const after = pending2[name];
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
        if (pending2[name] !== void 0) {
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
      const finish2 = () => {
        clearTimeout(timer);
        done();
      };
      void work.then(finish2, finish2);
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
    notify,
    failedLoad: (name, error) => ({ ...failedLoadExtra(name, error, pageMode()), model: name }),
    loaded: clearLoadFailures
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
  function sizeText4(bytes) {
    if (!Number.isFinite(bytes) || bytes < 0) {
      return null;
    }
    const gb = bytes / 1e9;
    return `${gb < 100 ? gb.toFixed(1) : Math.round(gb).toString()} GB`;
  }
  function progressText(progress) {
    const words = progress?.phase === "downloading" ? "Downloading…" : "Loading…";
    const shown3 = progress !== null && ["downloading", "loading", "ready"].includes(progress.phase);
    const fraction = shown3 ? progress.fraction : null;
    return fraction === null ? words : `${words} ${Math.floor(fraction * 100)}%`;
  }
  var REVEALED = "File Explorer opened at the model’s file.";
  function revealBody(row3, mode2) {
    if (!row3.downloaded) {
      return null;
    }
    if (row3.repo !== null) {
      return JSON.stringify({ model: row3.repo });
    }
    if (mode2 === "panel" || row3.file === null) {
      return null;
    }
    return JSON.stringify({ path: row3.file, model: row3.name });
  }
  var NOT_REMOVED_HERE = "Stored outside the Gateway's models folder; not removed here.";
  var NO_REMOVAL = { frees: void 0, confirming: false };
  function button8(row3, pending2) {
    if (pending2?.kind === "load") {
      return { label: progressText(pending2.progress), does: null };
    }
    if (row3.state === "loading" || row3.state === "downloading") {
      return { label: row3.state === "downloading" ? "Downloading…" : "Loading…", does: null };
    }
    if (!row3.downloaded) {
      return null;
    }
    const busy = pending2 !== void 0;
    return row3.loaded ? { label: "✓ Loaded", does: busy ? null : "unload" } : { label: "Load", does: busy ? null : "load" };
  }
  function unloadButton(row3, pending2) {
    const loading = pending2?.kind === "load" || row3.state === "loading" || row3.state === "downloading";
    if (!row3.loaded && !loading) {
      return null;
    }
    const asked2 = pending2?.kind === "unload" || pending2?.kind === "remove" || pending2?.kind === "load" && pending2.cancelling;
    return { label: "Unload", does: asked2 ? null : "unload" };
  }
  function removeParts(row3, pending2, removal) {
    if (!row3.removable) {
      return { remove: { label: "Remove from disk", does: null }, frees: null, removeNote: NOT_REMOVED_HERE, confirm: null };
    }
    const frees2 = removal.frees === void 0 ? null : sizeText4(removal.frees);
    const open = frees2 !== null && pending2 === void 0;
    return {
      // Pressed only once the number its question gives is known.
      remove: { label: "Remove from disk", does: open && !removal.confirming ? "remove" : null },
      frees: frees2 === null ? null : `Frees ${frees2}`,
      removeNote: null,
      confirm: open && removal.confirming ? `Remove ${row3.title} ${row3.quant} from disk? This frees ${frees2}.` : null
    };
  }
  function detailsView(row3, info2, pending2, memory2, removal = NO_REMOVAL, reveal2 = null) {
    const tags = [];
    if (info2?.vision === true) {
      tags.push("Vision");
    }
    const context = contextText(info2?.context ?? null);
    if (context !== null) {
      tags.push(context);
    }
    const size3 = row3.downloaded ? row3.sizeBytes : 0;
    return {
      name: row3.name,
      title: row3.title,
      author: row3.author,
      tags,
      quant: row3.quant,
      size: sizeText4(size3),
      fit: fitFor(size3, memory2) ?? null,
      button: button8(row3, pending2),
      note: !row3.downloaded && row3.repo === null ? "File not found" : null,
      unload: unloadButton(row3, pending2),
      error: row3.state === "failed" ? row3.error : null,
      ...removeParts(row3, pending2, removal),
      reveal: reveal2 === null ? null : { label: "Show in Explorer", does: reveal2.sending ? null : "reveal" },
      revealed: reveal2?.done === true ? REVEALED : null
    };
  }

  // src/screens/local/list.ts
  var FILTERS = [
    { id: "all", label: "All" },
    { id: "downloaded", label: "Downloaded" },
    { id: "available", label: "Available" }
  ];
  function filtered2(rows3, filter) {
    if (filter === "all") {
      return rows3;
    }
    return rows3.filter((row3) => row3.downloaded === (filter === "downloaded"));
  }
  function countText2(count6) {
    return `${count6} ${count6 === 1 ? "model" : "models"}`;
  }
  var TITLE_MAX = 30;
  function cut(title) {
    const characters2 = Array.from(title);
    return characters2.length > TITLE_MAX ? { text: `${characters2.slice(0, TITLE_MAX).join("")}…`, whole: title } : { text: title, whole: null };
  }
  function choose(rows3, selected) {
    if (selected !== null && rows3.some((row3) => row3.name === selected)) {
      return selected;
    }
    return rows3[0]?.name ?? null;
  }
  function rowStatus(row3, pending2) {
    if (pending2?.kind === "load") {
      return pending2.progress?.phase === "downloading" ? "Downloading…" : "Loading…";
    }
    if (row3.state === "loading") {
      return "Loading…";
    }
    return row3.state === "downloading" ? "Downloading…" : null;
  }
  function rowViews(rows3, selected, loads2) {
    return rows3.map((row3) => {
      const title = cut(row3.title);
      return {
        name: row3.name,
        text: title.text,
        whole: title.whole,
        author: row3.author,
        loaded: row3.loaded,
        status: rowStatus(row3, loads2[row3.name]),
        selected: row3.name === selected
      };
    });
  }

  // src/screens/local/controller.ts
  function openLocal(sources, show2) {
    let open = true;
    let filter = "all";
    let selected = null;
    let asked2 = null;
    let info2;
    let freesAsked = null;
    let removal = NO_REMOVAL;
    let reveal2 = { name: null, sending: false, done: false };
    const cleanup = makeCleanup();
    const update = () => {
      if (!open) {
        return;
      }
      const library2 = sources.library.now();
      const rows3 = filtered2(library2.rows, filter);
      selected = choose(rows3, selected);
      const loads2 = sources.loads.now();
      if (selected !== asked2) {
        ask(selected);
      }
      const row3 = rows3.find((one) => one.name === selected);
      const key = row3 !== void 0 && row3.downloaded && row3.removable ? `${row3.name} ${row3.sizeBytes}` : null;
      if (key !== freesAsked) {
        askFrees(key, row3);
      }
      if (reveal2.name !== selected) {
        reveal2 = { name: selected, sending: false, done: false };
      }
      const offered = row3 !== void 0 && sources.revealBody(row3) !== null;
      show2({
        known: library2.known,
        filter,
        count: countText2(rows3.length),
        rows: rowViews(rows3, selected, loads2),
        details: row3 === void 0 ? null : detailsView(row3, info2, loads2[row3.name], sources.memory.now(), removal, offered ? reveal2 : null)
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
    function askFrees(key, row3) {
      freesAsked = key;
      removal = NO_REMOVAL;
      if (key === null || row3 === void 0) {
        return;
      }
      void sources.frees(row3).then((frees2) => {
        if (open && freesAsked === key) {
          removal = { ...removal, frees: frees2 };
          update();
        }
      });
    }
    function showInExplorer(name) {
      const row3 = sources.library.now().rows.find((one) => one.name === name);
      const body = row3 === void 0 ? null : sources.revealBody(row3);
      if (body === null || reveal2.sending) {
        return;
      }
      reveal2 = { name, sending: true, done: false };
      update();
      void sources.reveal(body).then((opened3) => {
        if (open && reveal2.name === name) {
          reveal2 = { name, sending: false, done: opened3 };
          update();
        }
      });
    }
    cleanup.watch(sources.library, update);
    cleanup.watch(sources.memory, update);
    cleanup.watch(sources.loads, update);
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
          case "reveal":
            showInExplorer(name);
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
        cleanup.run();
      }
    };
  }

  // src/screens/local/draw-details.ts
  function showIf(shown3, visible) {
    shown3.hidden = !visible;
  }
  function liveButton(className, press) {
    const made2 = element("button", className);
    made2.type = "button";
    let does = null;
    made2.addEventListener("click", () => {
      if (does !== null) {
        press(does);
      }
    });
    return {
      element: made2,
      set(button14) {
        showIf(made2, button14 !== null);
        does = button14?.does ?? null;
        made2.disabled = does === null;
        if (made2.textContent !== (button14?.label ?? "")) {
          made2.textContent = button14?.label ?? "";
        }
      }
    };
  }
  function text7(shown3, words) {
    if (shown3.textContent !== words) {
      shown3.textContent = words;
    }
  }
  function drawDetails2(host, press, mode2) {
    const head2 = element("div", "rv-local-d-head");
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
    head2.append(logo, names);
    const tags = element("div", "rv-local-tags");
    const quant = element("div", "rv-local-quant");
    const q2 = element("span", "rv-local-q");
    const size3 = element("span", "rv-local-size");
    const fit = element("span", "rv-fit");
    const action = liveButton("rv-local-action", press);
    const note = element("span", "rv-local-note");
    quant.append(q2, size3, fit, action.element, note);
    const manage = element("div", "rv-local-manage");
    const unload = liveButton("rv-local-unload", press);
    const reveal2 = liveButton("rv-local-reveal", press);
    const remove = liveButton("rv-local-remove", press);
    const frees2 = element("span", "rv-local-frees");
    const removeNote = element("span", "rv-local-note");
    manage.append(unload.element, reveal2.element, remove.element, frees2, removeNote);
    const revealed = element("p", "rv-local-revealed");
    revealed.setAttribute("role", "status");
    const confirm = element("div", "rv-local-confirm");
    confirm.setAttribute("role", "alertdialog");
    const question4 = element("p", "rv-local-question");
    const yes = liveButton("rv-local-confirm-remove", press);
    const no = liveButton("rv-local-confirm-cancel", press);
    confirm.append(question4, yes.element, no.element);
    const error = element("p", "rv-local-error");
    error.setAttribute("role", "status");
    const errorLog = element("p", "rv-local-error-log");
    const logLink = element("button", "rv-local-log-link");
    logLink.type = "button";
    let openLog2 = null;
    logLink.addEventListener("click", () => openLog2?.());
    const logAside = element("span", "rv-local-log-aside");
    errorLog.append(logLink, logAside);
    const parts2 = [head2, tags, quant, manage, revealed, confirm, error, errorLog];
    let tagsShown = "";
    return (view) => {
      if (view === null) {
        host.replaceChildren();
        return;
      }
      if (host.firstChild !== head2) {
        host.replaceChildren(...parts2);
      }
      text7(title, view.title);
      text7(author, view.author);
      const tagText = JSON.stringify(view.tags);
      if (tagText !== tagsShown) {
        tagsShown = tagText;
        tags.replaceChildren(
          ...view.tags.map((tag) => element("span", tag === "Vision" ? "rv-local-tag rv-vision" : "rv-local-tag", tag))
        );
      }
      showIf(tags, view.tags.length > 0);
      text7(q2, view.quant);
      text7(size3, view.size ?? "—");
      showIf(fit, view.fit !== null);
      text7(fit, view.fit?.label ?? "");
      fit.className = view.fit === null ? "rv-fit" : `rv-fit rv-fit-${view.fit.tone}`;
      action.set(view.button);
      action.element.classList.toggle("rv-on", view.button?.does === "unload" || view.button?.label === "✓ Loaded");
      showIf(note, view.button === null && view.note !== null);
      text7(note, view.note ?? "");
      unload.set(view.unload);
      reveal2.set(view.reveal);
      showIf(revealed, view.revealed !== null);
      text7(revealed, view.revealed ?? "");
      remove.set(view.remove);
      showIf(frees2, view.frees !== null);
      text7(frees2, view.frees ?? "");
      showIf(removeNote, view.removeNote !== null);
      text7(removeNote, view.removeNote ?? "");
      showIf(manage, view.unload !== null || view.reveal !== null || view.remove !== null);
      showIf(confirm, view.confirm !== null);
      text7(question4, view.confirm ?? "");
      yes.set(view.confirm === null ? null : { label: "Remove", does: "confirm-remove" });
      no.set(view.confirm === null ? null : { label: "Cancel", does: "cancel-remove" });
      showIf(error, view.error !== null);
      text7(error, view.error ?? "");
      const extra = view.error === null ? null : failedLoadExtra(view.name, view.error, mode2);
      showIf(errorLog, extra !== null);
      openLog2 = extra?.link?.open ?? null;
      showIf(logLink, extra?.link !== void 0);
      text7(logLink, extra?.link === void 0 ? "" : `${extra.link.label} →`);
      showIf(logAside, extra?.aside !== void 0);
      text7(logAside, extra?.aside ?? "");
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
  function rowElement2(row3, actions) {
    const item2 = element("li", row3.selected ? "rv-local-row rv-selected" : "rv-local-row");
    const pick2 = element("button", "rv-local-pick");
    pick2.type = "button";
    if (row3.selected) {
      pick2.setAttribute("aria-current", "true");
    }
    pick2.addEventListener("click", () => actions.choose(row3.name));
    const name = element("span", "rv-local-name");
    const title = element("span", "rv-local-title", row3.text);
    if (row3.whole !== null) {
      title.title = row3.whole;
    }
    name.append(title);
    if (row3.loaded) {
      name.append(element("span", "rv-local-live", "● Loaded"));
    }
    if (row3.status !== null) {
      name.append(element("span", "rv-local-status", row3.status));
    }
    const meta = element("span", "rv-local-meta");
    meta.append(name, element("span", "rv-local-author", row3.author));
    pick2.append(mark(), meta);
    item2.append(pick2);
    return item2;
  }
  function drawList2(controls4, host, actions) {
    const group = element("div", "rv-local-filters");
    group.setAttribute("role", "group");
    group.setAttribute("aria-label", "Show");
    const buttons = /* @__PURE__ */ new Map();
    for (const filter of FILTERS) {
      const button14 = element("button", "rv-local-filter", filter.label);
      button14.type = "button";
      button14.addEventListener("click", () => actions.filter(filter.id));
      buttons.set(filter.id, button14);
      group.append(button14);
    }
    controls4.append(group);
    const head2 = element("div", "rv-local-head");
    const count6 = element("span", "rv-local-count");
    head2.append(count6);
    const rows3 = element("ul", "rv-local-rows");
    host.append(head2, rows3);
    let drawn = "";
    return (view) => {
      for (const [id, button14] of buttons) {
        button14.classList.toggle("rv-on", id === view.filter);
        button14.setAttribute("aria-pressed", String(id === view.filter));
      }
      count6.textContent = view.known ? view.count : "";
      const text8 = JSON.stringify(view.rows);
      if (text8 !== drawn) {
        drawn = text8;
        rows3.replaceChildren(...view.rows.map((row3) => rowElement2(row3, actions)));
      }
    };
  }

  // src/screens/local/draw.ts
  async function info(name) {
    return readInfo(jsonOf(await send("GET", `/admin/model-info?model=${encodeURIComponent(name)}`, null)));
  }
  async function frees(row3) {
    const body = previewBody(row3.repo);
    if (body === null) {
      return row3.sizeBytes;
    }
    return readFreed(jsonOf(await send("POST", "/admin/library/remove-preview", body))) ?? row3.sizeBytes;
  }
  async function reveal(body) {
    return report(await send("POST", "/admin/reveal", body)) !== void 0;
  }
  function draw10(host, context) {
    const controls4 = element("div", "rv-local-controls");
    const list2 = element("div", "rv-local-list");
    list2.setAttribute("aria-label", "Models on this computer");
    const details2 = element("div", "rv-local-details");
    const split = element("div", "rv-local-split");
    split.append(list2, details2);
    host.append(controls4, split);
    let local;
    const showList = drawList2(controls4, list2, {
      filter: (filter) => local?.filter(filter),
      choose: (name) => local?.choose(name)
    });
    const folders = element("a", "rv-local-folders", "📁 Model folders");
    folders.href = "#/model-folders";
    const add = element("a", "rv-local-add", "＋ Add a model");
    add.href = "#/discover";
    controls4.append(folders, add);
    const showDetails = drawDetails2(details2, (does) => local?.press(does), context.mode);
    local = openLocal(
      {
        library,
        memory,
        loads,
        load: (name) => void loads.load(name),
        unload: (name) => void loads.unload(name),
        remove: (name, title) => void loads.remove(name, title),
        info,
        frees,
        revealBody: (row3) => revealBody(row3, context.mode),
        reveal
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
    menu: { label: "Local", icon: "▦", order: 10 },
    modes: ["browser", "panel"],
    render: draw10
  });

  // src/services/requests.ts
  var STATUSES = ["running", "completed", "error", "cancelled"];
  function own(value, key) {
    return at(value, key);
  }
  function amount2(value) {
    if (value === null) {
      return null;
    }
    return typeof value === "number" && Number.isFinite(value) && value >= 0 ? value : void 0;
  }
  function textOrNull(value) {
    return value === null || typeof value === "string" ? value : void 0;
  }
  function readRow7(value) {
    const id = own(value, "id");
    const route = own(value, "route");
    const model = textOrNull(own(value, "model"));
    const withKey = own(value, "with_key");
    const status2 = own(value, "status");
    const startedAt = amount2(own(value, "started_at"));
    const durationMs = amount2(own(value, "duration_ms"));
    const promptPreview = own(value, "prompt_preview");
    const promptTruncated = own(value, "prompt_truncated");
    const replyTruncated = own(value, "reply_truncated");
    const numbers2 = ["prompt_tokens", "completion_tokens", "total_tokens", "tokens_per_second", "prompt_tokens_per_second", "decode_ms", "first_token_ms"].map((key) => amount2(own(value, key)));
    const stopReason = textOrNull(own(value, "stop_reason"));
    const error = textOrNull(own(value, "error"));
    if (typeof id !== "string" || typeof route !== "string" || model === void 0 || typeof withKey !== "boolean" || typeof status2 !== "string" || !STATUSES.includes(status2) || typeof startedAt !== "number" || typeof durationMs !== "number" || typeof promptPreview !== "string" || typeof promptTruncated !== "boolean" || typeof replyTruncated !== "boolean" || numbers2.some((one) => one === void 0) || stopReason === void 0 || error === void 0) {
      return void 0;
    }
    const [promptTokens, completionTokens, totalTokens, tokensPerSecond, promptTokensPerSecond, decodeMs, firstTokenMs] = numbers2;
    return {
      id,
      route,
      model,
      withKey,
      status: status2,
      startedAt,
      durationMs,
      promptPreview,
      promptTruncated,
      replyTruncated,
      promptTokens: promptTokens ?? null,
      completionTokens: completionTokens ?? null,
      totalTokens: totalTokens ?? null,
      tokensPerSecond: tokensPerSecond ?? null,
      promptTokensPerSecond: promptTokensPerSecond ?? null,
      decodeMs: decodeMs ?? null,
      firstTokenMs: firstTokenMs ?? null,
      stopReason,
      error
    };
  }
  function readQueue(value) {
    if (value === null) {
      return null;
    }
    const parts2 = ["capacity", "active", "queued", "free"].map((key) => amount2(own(value, key)));
    if (parts2.some((one) => typeof one !== "number")) {
      return void 0;
    }
    const [capacity, active, queued, free] = parts2;
    return { capacity: capacity ?? 0, active: active ?? 0, queued: queued ?? 0, free: free ?? 0 };
  }
  function readMonitor(value) {
    const status2 = own(value, "status");
    const activeModel = textOrNull(own(value, "active_model"));
    const contextLength = amount2(own(value, "context_length"));
    const queue = readQueue(own(value, "queue"));
    const enabled = own(value, "enabled");
    const entries2 = own(value, "entries");
    if (typeof status2 !== "string" || activeModel === void 0 || contextLength === void 0 || queue === void 0 || typeof enabled !== "boolean" || !Array.isArray(entries2)) {
      return void 0;
    }
    const rows3 = entries2.map(readRow7).filter((row3) => row3 !== void 0);
    return { status: status2, activeModel, contextLength, queue, enabled, rows: rows3 };
  }
  function readRequest(value) {
    const row3 = readRow7(value);
    const reply = own(value, "reply");
    const prompt = textOrNull(own(value, "prompt"));
    if (row3 === void 0 || typeof reply !== "string" || prompt === void 0) {
      return void 0;
    }
    return { ...row3, reply, prompt };
  }
  function requestAddress(id) {
    return `/admin/requests/${encodeURIComponent(id)}?include_prompt=true`;
  }
  var FIRST_LINE = 90;
  function firstLine(prompt) {
    const lines2 = prompt.split("\n").filter((line4) => line4.trim() !== "");
    const line3 = lines2.find((one) => one.startsWith("user:")) ?? lines2[0] ?? "";
    return Array.from(line3).slice(0, FIRST_LINE).join("");
  }
  function statusWords(status2) {
    return { running: "Running", completed: "Done", error: "Failed", cancelled: "Stopped" }[status2];
  }
  function fromWords(withKey) {
    return withKey ? "A program with the key" : "A program on this computer, no key";
  }
  function count4(value) {
    return value === null ? "—" : Math.round(value).toLocaleString("en-US");
  }
  function secondsText(ms) {
    return `${(ms / 1e3).toFixed(1)} s`;
  }
  function tokensText(prompt, reply) {
    return prompt === null && reply === null ? "—" : `${count4(prompt)} → ${count4(reply)}`;
  }
  function speedText(perSecond2) {
    return perSecond2 === null ? "—" : `${perSecond2.toFixed(1)} /s`;
  }
  function two3(value) {
    return String(value).padStart(2, "0");
  }
  function clockText(seconds) {
    const at3 = new Date(seconds * 1e3);
    return `${two3(at3.getHours())}:${two3(at3.getMinutes())}:${two3(at3.getSeconds())}`;
  }
  function clearQuestion(finished) {
    return finished === 1 ? "Clear the 1 finished request? Its prompt and reply are gone for good. Requests still running stay." : `Clear the ${finished.toLocaleString("en-US")} finished requests? Their prompts and replies are gone for good. Requests still running stay.`;
  }
  function perSecond(value) {
    return value === null ? "—" : `${value.toFixed(1)} tokens/s`;
  }
  function millis(value) {
    return value === null ? "—" : `${count4(value)} ms`;
  }
  function numbers(row3) {
    return [
      ["Status", row3.status === "cancelled" ? "Stopped (the program went away or stopped it)" : statusWords(row3.status)],
      ["Stop reason", row3.stopReason ?? "—"],
      ["Time", secondsText(row3.durationMs)],
      ["First words after", millis(row3.firstTokenMs)],
      ["Prompt tokens", count4(row3.promptTokens)],
      ["Reply tokens", count4(row3.completionTokens)],
      ["Total tokens", count4(row3.totalTokens)],
      ["Writing speed", perSecond(row3.tokensPerSecond)],
      ["Reading speed", perSecond(row3.promptTokensPerSecond)],
      ["Writing time", millis(row3.decodeMs)],
      ["From", fromWords(row3.withKey)],
      ["Monitor id", row3.id]
    ];
  }

  // src/services/logs.ts
  var FAMILIES = ["llama-server", "gateway"];
  var STATUSES2 = ["ok", "empty", "unreadable"];
  var RESETS = ["initial", "cursor_stale", "rotated", "truncated"];
  function own2(value, key) {
    return at(value, key);
  }
  function count5(value) {
    return typeof value === "number" && Number.isSafeInteger(value) && value >= 0 ? value : void 0;
  }
  function readSource(value) {
    const id = own2(value, "id");
    const family = own2(value, "family");
    const label = own2(value, "label");
    const path = own2(value, "path");
    const size3 = count5(own2(value, "size_bytes"));
    const modified = count5(own2(value, "modified_at"));
    const current = own2(value, "is_current");
    if (typeof id !== "string" || typeof family !== "string" || !FAMILIES.includes(family) || typeof label !== "string" || typeof path !== "string" || size3 === void 0 || modified === void 0 || typeof current !== "boolean") {
      return void 0;
    }
    return { id, family, label, path, size: size3, modified, current };
  }
  function readSources(value) {
    const sources = own2(value, "sources");
    const defaultId = own2(value, "default_source_id");
    const dir = own2(value, "log_dir");
    if (!Array.isArray(sources) || defaultId !== null && typeof defaultId !== "string" || typeof dir !== "string") {
      return void 0;
    }
    const read2 = sources.map(readSource).filter((source) => source !== void 0);
    return { sources: read2, defaultId, dir };
  }
  function readLog(value) {
    const status2 = own2(value, "status");
    const reason = own2(value, "reason");
    const path = own2(value, "path");
    const lines2 = own2(value, "lines");
    const cursor = own2(value, "cursor");
    const reset = own2(value, "reset");
    const resetReason = own2(value, "reset_reason");
    const dropped = count5(own2(value, "dropped_bytes"));
    const truncatedHead = own2(value, "truncated_head");
    const text8 = (field2) => field2 === null || typeof field2 === "string";
    if (typeof status2 !== "string" || !STATUSES2.includes(status2) || !text8(reason) || !text8(path) || !text8(cursor) || !Array.isArray(lines2) || !lines2.every((line3) => typeof line3 === "string") || typeof reset !== "boolean" || dropped === void 0 || typeof truncatedHead !== "boolean") {
      return void 0;
    }
    const why2 = reset && typeof resetReason === "string" && RESETS.includes(resetReason) ? resetReason : null;
    return {
      status: status2,
      reason,
      path,
      lines: lines2,
      cursor,
      reset: reset ? why2 ?? "initial" : null,
      dropped,
      truncatedHead
    };
  }
  function logAddress(source, cursor) {
    const query = new URLSearchParams();
    if (source !== null) {
      query.set("source", source);
    }
    if (cursor !== null) {
      query.set("cursor", cursor);
    }
    const text8 = query.toString();
    return text8 === "" ? "/admin/logs" : `/admin/logs?${text8}`;
  }
  var GATEWAY_LEVEL = /^\S+\s+(ERROR|WARN|INFO|DEBUG|TRACE)\b/;
  var FAILED2 = /fail|error|out of memory|exiting/i;
  var WARNING = /\bwarn(ing)?\b/i;
  function lineKind(family, text8) {
    if (family === "gateway") {
      const level = GATEWAY_LEVEL.exec(text8)?.[1];
      if (level === "ERROR") {
        return "err";
      }
      if (level === "WARN") {
        return "warn";
      }
      return level === "DEBUG" || level === "TRACE" ? "dbg" : "";
    }
    if (text8.startsWith("#")) {
      return "cmd";
    }
    if (FAILED2.test(text8)) {
      return "err";
    }
    return WARNING.test(text8) ? "warn" : "";
  }
  function sizeText5(bytes) {
    return bytes === 0 ? "empty" : `${Math.round(bytes / 1024).toLocaleString("en-US")} KB`;
  }
  var MONTHS = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
  function two4(value) {
    return String(value).padStart(2, "0");
  }
  function sameDay(a, b) {
    return a.getFullYear() === b.getFullYear() && a.getMonth() === b.getMonth() && a.getDate() === b.getDate();
  }
  function whenText(seconds, now) {
    const at3 = new Date(seconds * 1e3);
    const time = `${two4(at3.getHours())}:${two4(at3.getMinutes())}`;
    if (sameDay(at3, now)) {
      return time;
    }
    const yesterday = new Date(now.getFullYear(), now.getMonth(), now.getDate() - 1);
    if (sameDay(at3, yesterday)) {
      return `Yesterday ${time}`;
    }
    const year = at3.getFullYear() === now.getFullYear() ? "" : ` ${at3.getFullYear()}`;
    return `${at3.getDate()} ${MONTHS[at3.getMonth()] ?? ""}${year} ${time}`;
  }
  var REDACTED = "<redacted>";
  function redactedParts(text8) {
    const parts2 = [];
    text8.split(REDACTED).forEach((piece, index) => {
      if (index > 0) {
        parts2.push(null);
      }
      if (piece !== "") {
        parts2.push(piece);
      }
    });
    return parts2;
  }
  var STARTED_AGAIN = "This log started again here.";
  var SKIPPED = "Some lines were skipped";
  function dividerFor(family, label, reset) {
    if (reset === null || reset === "initial") {
      return null;
    }
    if (family === "gateway" && label === "gateway.log" && reset === "rotated") {
      return "The Gateway started again, so a new gateway.log began here (the earlier lines are now in gateway.log.1).";
    }
    return STARTED_AGAIN;
  }

  // src/screens/logs/controller.ts
  var PANEL_LINE2 = "Logs and requests can only be read with the page opened in a browser: open Settings from the tray.";
  var FOLLOW_MS = 2e3;
  var MAX_LINES = 5e3;
  var FALLBACK_NAME = "runvil-gateway-logs.zip";
  var GROUPS2 = [
    ["Model servers (newest first)", "llama-server"],
    ["The Gateway (this run, then earlier runs)", "gateway"]
  ];
  function footer(follow, current) {
    if (!follow) {
      return "Follow is off: this is the log as it was when you opened it.";
    }
    return current ? "Following: new lines appear as they are written." : "Following, but nothing writes to this log any more.";
  }
  function openLogs(mode2, deps, show2, first = null) {
    if (mode2 === "panel") {
      show2({ kind: "panel", line: PANEL_LINE2 });
      return {
        choose: () => void 0,
        follow: () => void 0,
        exportLogs: () => Promise.resolve(),
        closeExportNote: () => void 0,
        open: () => void 0,
        stop: () => void 0
      };
    }
    let open = true;
    let list2;
    let chosen = null;
    let generation = 0;
    let status2 = "waiting";
    let message = null;
    let path = null;
    let lines2 = [];
    let dividers = [];
    let next = 1;
    let cursor = null;
    let truncatedHead = false;
    let follow = false;
    let stopFollow;
    let ready = false;
    let exporting = false;
    let exportNote = null;
    let bottom = 0;
    let marked = /* @__PURE__ */ new Set();
    const source = () => list2?.sources.find((one) => one.id === chosen);
    const draw17 = () => {
      if (!open) {
        return;
      }
      const now = deps.now();
      const groups = GROUPS2.map(([heading2, family]) => ({
        heading: heading2,
        sources: (list2?.sources ?? []).filter((one) => one.family === family).map((one) => ({
          id: one.id,
          label: one.label,
          meta: `${sizeText5(one.size)} · ${whenText(one.modified, now)}`,
          running: one.current ? family === "gateway" ? "this run" : "running" : null,
          on: one.id === chosen
        }))
      })).filter((group) => group.sources.length > 0);
      const current = source()?.current ?? false;
      const cut2 = truncatedHead && lines2.length > 0;
      show2({
        kind: "shown",
        groups,
        dir: list2?.dir ?? "",
        path: source()?.path ?? path,
        status: status2,
        message,
        lines: lines2,
        dividers,
        earlier: cut2 ? `Earlier lines are not shown: this is the end of the log (its last ${lines2.length.toLocaleString("en-US")} lines). Export logs saves more.` : null,
        follow,
        following: follow && current,
        footer: footer(follow, current),
        exporting,
        exportNote,
        bottom
      });
    };
    const append = (added, divider) => {
      const family = source()?.family ?? "gateway";
      if (divider !== null && added.length > 0) {
        dividers.push({ before: next, text: divider });
      }
      for (const text8 of added) {
        lines2.push({ n: next, text: text8, kind: lineKind(family, text8), marked: marked.has(text8.trim()) });
        next += 1;
      }
      if (lines2.length > MAX_LINES) {
        lines2 = lines2.slice(lines2.length - MAX_LINES);
        truncatedHead = true;
        const first2 = lines2[0]?.n ?? next;
        dividers = dividers.filter((one) => one.before > first2);
      }
    };
    const took = (mine, read2, fresh) => {
      if (mine !== generation || read2 === void 0) {
        return;
      }
      status2 = read2.status;
      path = read2.path ?? path;
      message = read2.status === "empty" ? read2.reason ?? "This log is empty." : read2.status === "unreadable" ? read2.reason ?? "This log could not be read." : null;
      cursor = read2.cursor ?? cursor;
      if (fresh) {
        lines2 = [];
        dividers = [];
        next = 1;
        truncatedHead = read2.truncatedHead;
        append(read2.lines, null);
      } else {
        const family = source()?.family ?? "gateway";
        const started = dividerFor(family, source()?.label ?? "", read2.reset);
        if (read2.dropped > 0 && read2.lines.length > 0) {
          dividers.push({ before: next, text: SKIPPED });
        }
        append(read2.lines, started);
      }
      draw17();
    };
    const followRead = async () => {
      const mine = generation;
      const answer = await deps.read(logAddress(chosen, cursor));
      took(mine, readLog(answer), cursor === null);
    };
    const startFollow = () => {
      stopFollow?.();
      stopFollow = deps.every(FOLLOW_MS, followRead);
    };
    const load = async (id, target = null) => {
      generation += 1;
      const mine = generation;
      stopFollow?.();
      stopFollow = void 0;
      chosen = id;
      marked = /* @__PURE__ */ new Set();
      if (target !== null) {
        follow = false;
      }
      ready = false;
      cursor = null;
      status2 = "waiting";
      message = null;
      lines2 = [];
      dividers = [];
      truncatedHead = false;
      bottom += 1;
      draw17();
      const listed = readSources(await deps.sources());
      if (mine !== generation || !open) {
        return;
      }
      if (listed !== void 0) {
        list2 = listed;
        if (target !== null) {
          const pick2 = chooseSource(listed.sources, target);
          chosen = pick2.id;
          marked = new Set(pick2.marked.map((line3) => line3.trim()));
        }
        chosen ??= listed.defaultId;
      }
      path = source()?.path ?? null;
      draw17();
      const answer = await deps.read(logAddress(chosen, null));
      took(mine, readLog(answer), true);
      if (mine === generation && open) {
        ready = true;
        if (follow) {
          startFollow();
        }
      }
    };
    void load(null, first);
    return {
      choose(id) {
        if (open) {
          void load(id);
        }
      },
      follow() {
        if (!open) {
          return;
        }
        follow = !follow;
        if (follow) {
          bottom += 1;
          if (ready) {
            startFollow();
          }
        } else {
          stopFollow?.();
          stopFollow = void 0;
        }
        draw17();
      },
      async exportLogs() {
        if (!open || exporting) {
          return;
        }
        exporting = true;
        exportNote = null;
        draw17();
        const got = await deps.exportLogs();
        exporting = false;
        if (got !== void 0 && "file" in got) {
          const name = got.name ?? FALLBACK_NAME;
          deps.save(got.file, name);
          const count6 = list2?.sources.length ?? 0;
          exportNote = { ok: true, text: `Saved ${name} (${count6} log${count6 === 1 ? "" : "s"}) to your Downloads folder.` };
        } else if (got !== void 0) {
          exportNote = { ok: false, text: got.words };
        }
        draw17();
      },
      closeExportNote() {
        exportNote = null;
        draw17();
      },
      open(target) {
        if (open) {
          void load(null, target);
        }
      },
      stop() {
        open = false;
        stopFollow?.();
        stopFollow = void 0;
      }
    };
  }

  // src/screens/logs/draw-logs.ts
  function button9(className, text8, run) {
    const made2 = element("button", className, text8);
    made2.type = "button";
    made2.addEventListener("click", run);
    return made2;
  }
  function chip2() {
    return element("span", "rv-logs-red", "<redacted>");
  }
  function withChips(text8) {
    return redactedParts(text8).map((part2) => part2 === null ? chip2() : document.createTextNode(part2));
  }
  function lineRow(line3, fresh) {
    const classes = ["rv-logs-ln"];
    if (line3.kind !== "") {
      classes.push(`rv-logs-${line3.kind}`);
    }
    if (line3.marked) {
      classes.push("rv-logs-hl");
    }
    if (fresh) {
      classes.push("rv-logs-new");
    }
    const row3 = element("div", classes.join(" "));
    const text8 = element("span", "rv-logs-text");
    text8.append(...withChips(line3.text));
    row3.append(element("span", "rv-logs-no", String(line3.n)), text8);
    return row3;
  }
  function rows(lines2, dividers, fresh) {
    const made2 = [];
    for (const line3 of lines2) {
      for (const divider of dividers) {
        if (divider.before === line3.n) {
          made2.push(element("div", "rv-logs-divider", divider.text));
        }
      }
      made2.push(lineRow(line3, fresh));
    }
    return made2;
  }
  function sourceList(groups, act) {
    const made2 = [];
    for (const group of groups) {
      made2.push(element("div", "rv-logs-src-h", group.heading));
      for (const one of group.sources) {
        const entry = button9(one.on ? "rv-logs-src rv-on" : "rv-logs-src", "", () => act.choose(one.id));
        entry.setAttribute("aria-pressed", String(one.on));
        const meta = element("span", "rv-logs-meta", one.meta);
        if (one.running !== null) {
          meta.append(" · ", element("span", "rv-logs-run", one.running));
        }
        entry.append(element("span", "rv-logs-nm", one.label), meta);
        made2.push(entry);
      }
    }
    return made2;
  }
  function logsView(host, act) {
    const body = element("div", "rv-logs-main");
    host.replaceChildren(body);
    const notice = element("div", "rv-logs-notice");
    const sources = element("div", "rv-logs-sources");
    const path = element("span", "rv-logs-path");
    const follow = button9("rv-logs-switch", "", () => act.follow());
    const exporting = button9("rv-logs-export", "", () => act.exportLogs());
    const head2 = element("div", "rv-logs-head");
    head2.append(path, follow, exporting);
    const earlier = element("div", "rv-logs-earlier");
    const lines2 = element("div", "rv-logs-lines");
    const foot = element("div", "rv-logs-foot");
    const pane = element("div", "rv-logs-pane");
    pane.append(head2, earlier, lines2, foot);
    const split = element("div", "rv-logs-wrap");
    split.append(sources, pane);
    let panel = false;
    let drawnKey = "";
    let drawnFirst = 0;
    let drawnLast = 0;
    let drawnDividers = 0;
    let drawnList = "";
    const showLines = (view) => {
      const key = `${view.bottom}|${view.path ?? ""}|${view.status}|${view.message ?? ""}`;
      const first = view.lines[0]?.n ?? 0;
      const lastLine = view.lines[view.lines.length - 1]?.n ?? 0;
      const atEnd = lines2.scrollTop + lines2.clientHeight >= lines2.scrollHeight - 8;
      const oldDividers = view.dividers.filter((one) => one.before <= drawnLast).length;
      const appendOnly = key === drawnKey && first === drawnFirst && first !== 0 && oldDividers === drawnDividers && lastLine >= drawnLast;
      if (appendOnly) {
        lines2.append(...rows(view.lines.filter((line3) => line3.n > drawnLast), view.dividers, true));
      } else if (view.lines.length === 0) {
        const words = view.status === "waiting" ? "Reading the log…" : view.message ?? "This log is empty.";
        lines2.replaceChildren(element("div", "rv-logs-empty", words));
      } else {
        lines2.replaceChildren(...rows(view.lines, view.dividers, false));
      }
      const fresh = key !== drawnKey;
      drawnKey = key;
      drawnFirst = first;
      drawnLast = lastLine;
      drawnDividers = view.dividers.length;
      const hl = fresh ? lines2.querySelector(".rv-logs-hl") : null;
      if (hl !== null) {
        lines2.scrollTop = Math.max(0, hl.offsetTop - 120);
      } else if (fresh || view.follow && atEnd) {
        lines2.scrollTop = lines2.scrollHeight;
      }
    };
    return (view) => {
      if (view.kind === "panel") {
        panel = true;
        body.replaceChildren(element("div", "rv-logs-panel-only", view.line));
        return;
      }
      if (panel || body.firstChild === null) {
        panel = false;
        body.replaceChildren(notice, split);
      }
      if (view.exportNote === null) {
        notice.hidden = true;
        notice.replaceChildren();
      } else {
        notice.hidden = false;
        notice.className = view.exportNote.ok ? "rv-logs-notice rv-ok" : "rv-logs-notice rv-err";
        notice.replaceChildren(element("span", "rv-logs-notice-text", view.exportNote.text), button9("rv-logs-close", "✕", () => act.closeExportNote()));
        notice.lastElementChild?.setAttribute("aria-label", "Close");
      }
      const list2 = JSON.stringify([view.groups, view.dir]);
      if (list2 !== drawnList) {
        drawnList = list2;
        const folder = element("div", "rv-logs-folder", "Folder: ");
        folder.append(element("span", "rv-logs-mono", view.dir));
        sources.replaceChildren(...sourceList(view.groups, act), folder);
      }
      path.textContent = view.path ?? "";
      follow.className = view.follow ? "rv-logs-switch rv-on" : "rv-logs-switch";
      follow.setAttribute("aria-pressed", String(view.follow));
      follow.replaceChildren(element("span", "rv-logs-track"), "Follow");
      exporting.disabled = view.exporting;
      exporting.replaceChildren(...view.exporting ? [element("span", "rv-logs-spin"), "Preparing the ZIP…"] : ["Export logs"]);
      earlier.textContent = view.earlier ?? "";
      if (view.earlier === null) {
        earlier.remove();
      } else if (earlier.parentElement === null) {
        pane.insertBefore(earlier, lines2);
      }
      showLines(view);
      const footText = element("span", "rv-logs-foot-text", view.footer);
      const keys = element("span", "rv-logs-foot-keys", "Keys are hidden by the Gateway: ");
      keys.append(chip2());
      foot.replaceChildren(...view.following ? [element("span", "rv-logs-spin"), footText, keys] : [footText, keys]);
    };
  }

  // src/screens/logs/draw-requests.ts
  var PRIVACY = "The newest 50 chats sent to the Gateway (Workshop's and other programs', local and online models), kept in memory only and emptied when the Gateway restarts. Only this page, opened in a browser from the tray, can read them. Prompts are kept as text: pictures show as [image], and keys and headers are never kept.";
  var HEADINGS = ["Started", "Model", "Route", "From", "Status", "Time", "Tokens in → out", "Speed"];
  function button10(className, text8, run) {
    const made2 = element("button", className, text8);
    made2.type = "button";
    made2.addEventListener("click", (event) => {
      event.stopPropagation();
      run();
    });
    return made2;
  }
  function labelled(className, ...parts2) {
    const made2 = element("span", className);
    made2.append(...parts2.map((part2) => typeof part2 === "string" ? document.createTextNode(part2) : element("b", "", part2.bold)));
    return made2;
  }
  function statusLine(view, act) {
    const line3 = element("div", "rv-req-stat");
    line3.append(element("span", view.status.tone === "" ? "rv-req-pill" : `rv-req-pill rv-${view.status.tone}`, view.status.words));
    line3.append(
      view.model === null ? element("span", "rv-req-model", "No model loaded") : labelled("rv-req-model", "Model loaded: ", { bold: view.model }, ...view.context === null ? [] : [` · context ${view.context}`])
    );
    if (view.queue !== null) {
      line3.append(
        labelled("rv-req-queue", "Queue: ", { bold: String(view.queue.running) }, " running, ", { bold: String(view.queue.waiting) }, " waiting, ", { bold: String(view.queue.free) }, " free")
      );
    }
    if (view.recording) {
      line3.append(labelled("rv-req-recording", "Recording: ", { bold: "on" }));
    } else {
      const off = element("span", "rv-req-recording");
      off.append(element("span", "rv-req-pill rv-warn", "Recording is off"), " new chats are not recorded (Settings > Gateway)");
      line3.append(off);
    }
    const right = element("span", "rv-req-right");
    right.append(button10("rv-req-clear", "Clear finished", () => act.askClear()));
    line3.append(right);
    return line3;
  }
  function question3(words, act) {
    const box = element("div", "rv-req-confirm");
    box.setAttribute("role", "alertdialog");
    const buttons = element("div", "rv-req-btns");
    buttons.append(button10("rv-req-yes", "Clear", () => act.clear()), button10("rv-req-no", "Cancel", () => act.cancelClear()));
    box.append(element("span", "rv-req-question", words), buttons);
    return box;
  }
  function cell(className, text8) {
    return element("td", className, text8);
  }
  function details(row3, detail2, act) {
    const box = element("div", "rv-req-detail");
    if (detail2.error !== null) {
      const error = element("div", "rv-req-err");
      error.append(element("span", "rv-req-err-text", detail2.error));
      if (detail2.link !== null) {
        error.append(" ", button10("rv-req-log", detail2.link, () => act.openLog(row3.id)));
      }
      box.append(error);
    }
    box.append(element("h4", "rv-req-h", "Prompt"), element("pre", "rv-req-prompt", detail2.prompt));
    if (detail2.promptLetGo) {
      box.append(element("div", "rv-req-cut", "Only the first 360 characters were kept: the full prompt was let go to make room for newer ones."));
    }
    const replyHead = element("h4", "rv-req-h", "Reply");
    if (detail2.writing) {
      replyHead.append(" ", element("span", "rv-req-pill rv-acc rv-req-writing", "still writing"));
    }
    box.append(replyHead);
    if (detail2.noReply) {
      box.append(element("pre", "rv-req-reply rv-req-none", "(no reply)"));
    } else {
      box.append(element("pre", "rv-req-reply", detail2.writing ? `${detail2.reply} ▍` : detail2.reply));
    }
    if (detail2.replyCut) {
      box.append(element("div", "rv-req-cut", "The reply passed 12,000 characters; only the first 12,000 were kept."));
    }
    const kv = element("div", "rv-req-kv");
    for (const [label, value] of detail2.numbers) {
      const pair = element("div", "");
      pair.append(element("span", "", label), element("b", "", value));
      kv.append(pair);
    }
    box.append(element("h4", "rv-req-h", "Numbers"), kv);
    if (detail2.online) {
      box.append(element("div", "rv-req-online", "An online model: its provider gives no speeds, so they show as —."));
    }
    return box;
  }
  function rows2(row3, act) {
    const line3 = element("tr", row3.open ? "rv-req-row rv-open" : "rv-req-row");
    line3.tabIndex = 0;
    line3.setAttribute("aria-expanded", String(row3.open));
    line3.addEventListener("click", () => act.open(row3.id));
    line3.addEventListener("keydown", (event) => {
      if (event.key === "Enter" || event.key === " ") {
        event.preventDefault();
        act.open(row3.id);
      }
    });
    const model = cell("rv-req-m", row3.model);
    model.append(element("span", "rv-req-prev", row3.preview));
    const status2 = element("td", "");
    status2.append(element("span", `rv-req-st rv-${row3.status}`, row3.statusWords));
    line3.append(cell("rv-req-num rv-req-left", row3.started), model, cell("rv-req-r", row3.route), cell("", row3.from), status2, cell("rv-req-num", row3.time), cell("rv-req-num", row3.tokens), cell("rv-req-num", row3.speed));
    if (!row3.open) {
      return [line3];
    }
    const more = element("tr", "rv-req-detail-row");
    const wide = element("td", "rv-req-wide");
    wide.colSpan = HEADINGS.length;
    wide.append(row3.detail === null ? element("div", "rv-req-detail rv-req-reading", "Reading…") : details(row3, row3.detail, act));
    more.append(wide);
    return [line3, more];
  }
  function table(view, act) {
    const box = element("div", "rv-req-box");
    const made2 = element("table", "rv-req-table");
    const head2 = element("tr", "");
    HEADINGS.forEach((words, index) => head2.append(element("th", index >= 5 ? "rv-req-num" : "", words)));
    made2.append(head2);
    if (view.empty !== null) {
      const empty = element("tr", "");
      const wide = element("td", "");
      wide.colSpan = HEADINGS.length;
      wide.append(element("div", "rv-req-empty", view.empty));
      empty.append(wide);
      made2.append(empty);
    } else if (!view.known) {
      const waiting = element("tr", "");
      const wide = element("td", "");
      wide.colSpan = HEADINGS.length;
      wide.append(element("div", "rv-req-empty", "Reading the requests…"));
      waiting.append(wide);
      made2.append(waiting);
    }
    for (const row3 of view.rows) {
      made2.append(...rows2(row3, act));
    }
    box.append(made2);
    return box;
  }
  function requestsView(host, act) {
    let drawn = "";
    return (view) => {
      const key = JSON.stringify(view);
      if (key === drawn) {
        return;
      }
      drawn = key;
      if (view.kind === "panel") {
        host.replaceChildren(element("div", "rv-logs-panel-only", view.line));
        return;
      }
      const kept = ["rv-req-prompt", "rv-req-reply"].map((name) => host.querySelector(`.${name}`)?.scrollTop ?? 0);
      const parts2 = [statusLine(view, act)];
      if (view.question !== null) {
        parts2.push(question3(view.question, act));
      }
      parts2.push(table(view, act), element("p", "rv-req-privacy", PRIVACY));
      host.replaceChildren(...parts2);
      ["rv-req-prompt", "rv-req-reply"].forEach((name, index) => {
        const box = host.querySelector(`.${name}`);
        if (box !== null) {
          box.scrollTop = kept[index] ?? 0;
        }
      });
    };
  }

  // src/screens/logs/requests.ts
  var REFRESH_MS = 2e3;
  var STATUS = {
    generating: { words: "Generating", tone: "acc" },
    ready: { words: "Ready", tone: "good" }
  };
  function openRequests(mode2, deps, show2) {
    if (mode2 === "panel") {
      show2({ kind: "panel", line: PANEL_LINE2 });
      return {
        visible: () => void 0,
        open: () => void 0,
        askClear: () => void 0,
        cancelClear: () => void 0,
        clear: () => Promise.resolve(),
        openLog: () => void 0,
        stop: () => void 0
      };
    }
    let alive = true;
    let monitor;
    let opened3 = null;
    let detail2 = null;
    let asking = false;
    let models = null;
    let stopModels;
    const target = (row3) => {
      const model = models?.find((one) => one.name === row3.model);
      if (row3.error === null || model === void 0 || !isLoadFailure(row3.error, model.name)) {
        return null;
      }
      return model.state === "failed" && model.error !== null ? failedLoadTarget(model.name, model.error) : null;
    };
    const detailView = (full) => {
      const link = target(full);
      const local = models?.some((one) => one.name === full.model) ?? true;
      return {
        error: full.error,
        link: link === null ? null : linkWords(link),
        prompt: full.prompt ?? full.promptPreview,
        promptLetGo: full.prompt === null,
        reply: full.reply,
        noReply: full.status === "error" && full.reply === "",
        writing: full.status === "running",
        replyCut: full.replyTruncated,
        numbers: numbers(full),
        online: !local && full.status === "completed" && full.tokensPerSecond === null
      };
    };
    const rowView = (row3) => ({
      id: row3.id,
      started: clockText(row3.startedAt),
      model: row3.model ?? "—",
      preview: firstLine(row3.promptPreview),
      route: row3.route,
      from: fromWords(row3.withKey),
      status: row3.status,
      statusWords: statusWords(row3.status),
      time: secondsText(row3.durationMs),
      tokens: tokensText(row3.promptTokens, row3.completionTokens),
      speed: speedText(row3.tokensPerSecond),
      open: row3.id === opened3,
      detail: row3.id === opened3 && detail2?.id === row3.id ? detailView(detail2) : null
    });
    const draw17 = () => {
      if (!alive) {
        return;
      }
      const rows3 = monitor?.rows ?? [];
      const finished = rows3.filter((row3) => row3.status !== "running").length;
      const queue = monitor?.queue ?? null;
      const context = monitor?.contextLength ?? null;
      show2({
        kind: "shown",
        known: monitor !== void 0,
        count: monitor === void 0 ? null : rows3.length,
        status: STATUS[monitor?.status ?? ""] ?? { words: "Idle", tone: "" },
        model: monitor?.activeModel ?? null,
        context: context === null ? null : context.toLocaleString("en-US"),
        queue: queue === null ? null : { running: queue.active, waiting: queue.queued, free: queue.free },
        recording: monitor?.enabled ?? true,
        question: asking ? clearQuestion(finished) : null,
        rows: rows3.map(rowView),
        empty: monitor !== void 0 && rows3.length === 0 ? "No requests recorded yet." : null
      });
    };
    const readOne = async (id) => {
      const answer = await deps.one(id);
      if (!alive || opened3 !== id) {
        return;
      }
      if (answer === null) {
        opened3 = null;
        detail2 = null;
      } else {
        detail2 = readRequest(answer) ?? detail2;
      }
      draw17();
    };
    const tick = async () => {
      const read2 = readMonitor(await deps.list());
      if (!alive || read2 === void 0) {
        return;
      }
      monitor = read2;
      const row3 = opened3 === null ? void 0 : read2.rows.find((one) => one.id === opened3);
      if (opened3 !== null && row3 === void 0) {
        opened3 = null;
        detail2 = null;
      }
      draw17();
      if (row3 !== void 0 && (detail2?.id !== row3.id || detail2.status === "running" || detail2.status !== row3.status)) {
        await readOne(row3.id);
      }
    };
    const stopTimer = deps.every(REFRESH_MS, tick);
    return {
      visible(on) {
        if (!alive) {
          return;
        }
        if (on && stopModels === void 0) {
          stopModels = deps.models((now) => {
            models = now;
            draw17();
          });
        } else if (!on) {
          stopModels?.();
          stopModels = void 0;
          models = null;
        }
      },
      open(id) {
        if (!alive) {
          return;
        }
        if (opened3 === id) {
          opened3 = null;
          detail2 = null;
          draw17();
          return;
        }
        opened3 = id;
        detail2 = null;
        draw17();
        void readOne(id);
      },
      askClear() {
        asking = true;
        draw17();
      },
      cancelClear() {
        asking = false;
        draw17();
      },
      async clear() {
        if (!alive) {
          return;
        }
        asking = false;
        draw17();
        if (await deps.clear()) {
          await tick();
        }
      },
      openLog(id) {
        const row3 = monitor?.rows.find((one) => one.id === id);
        const link = row3 === void 0 ? null : target(row3);
        if (link !== null) {
          deps.openLog(link);
        }
      },
      stop() {
        alive = false;
        stopTimer();
        stopModels?.();
        stopModels = void 0;
      }
    };
  }

  // src/screens/logs/draw.ts
  var NOTE4 = "See what the Gateway and its model servers wrote, for example why a model failed to load, and the recent chats sent to the Gateway.";
  function save(file, name) {
    const address2 = URL.createObjectURL(file);
    const link = element("a", "rv-logs-save");
    link.href = address2;
    link.download = name;
    document.body.append(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(address2), 1e4);
  }
  var PAGE5 = {
    sources: () => call("GET", "/admin/logs/sources"),
    read: (address2) => call("GET", address2),
    exportLogs: () => fileInBrowser("/admin/logs/export"),
    save,
    every: (ms, task) => every(ms, task),
    now: () => /* @__PURE__ */ new Date()
  };
  var MONITOR = {
    list: () => call("GET", "/admin/requests"),
    async one(id) {
      const answer = await send("GET", requestAddress(id), null);
      return answer?.status === 404 ? null : report(answer);
    },
    clear: async () => await call("DELETE", "/admin/requests") !== void 0,
    every: (ms, task) => every(ms, task),
    models: (watcher) => library.watch((now) => watcher(now.known ? now.rows.map(({ name, state: state2, error }) => ({ name, state: state2, error })) : null)),
    openLog
  };
  function tabButton(words, run) {
    const made2 = element("button", "rv-logs-tab", words);
    made2.type = "button";
    made2.setAttribute("role", "tab");
    made2.addEventListener("click", run);
    return made2;
  }
  function draw11(host, context) {
    const own3 = element("div", "rv-logs-screen");
    const top = element("div", "rv-logs-top");
    top.append(element("h1", "rv-logs-title", "Logs"), element("p", "rv-logs-note", NOTE4));
    const tabs = element("div", "rv-logs-tabs");
    tabs.setAttribute("role", "tablist");
    const logsHost = element("div", "rv-logs-tab-logs");
    const requestsHost = element("div", "rv-logs-tab-requests");
    own3.append(top, tabs, logsHost, requestsHost);
    host.append(own3);
    let tab = "logs";
    let count6 = null;
    let screen;
    let requests;
    const logsTab = tabButton("Logs", () => show2("logs"));
    const requestsTab = tabButton("Requests", () => show2("requests"));
    const counted = element("span", "rv-logs-count");
    requestsTab.append(counted);
    tabs.append(logsTab, requestsTab);
    const drawTabs = () => {
      for (const [button14, mine] of [
        [logsTab, "logs"],
        [requestsTab, "requests"]
      ]) {
        button14.className = tab === mine ? "rv-logs-tab rv-on" : "rv-logs-tab";
        button14.setAttribute("aria-selected", String(tab === mine));
      }
      counted.textContent = count6 === null ? "" : ` ${count6.toLocaleString("en-US")}`;
    };
    const show2 = (which) => {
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
      closeExportNote: () => screen?.closeExportNote()
    });
    const showRequests = requestsView(requestsHost, {
      open: (id) => requests?.open(id),
      askClear: () => requests?.askClear(),
      cancelClear: () => requests?.cancelClear(),
      clear: () => void requests?.clear(),
      openLog: (id) => requests?.openLog(id)
    });
    screen = openLogs(context.mode, PAGE5, showLogs, takeTarget());
    requests = openRequests(context.mode, MONITOR, (view) => {
      showRequests(view);
      count6 = view.kind === "shown" ? view.count : null;
      drawTabs();
    });
    const unwatch = watchTarget(() => {
      const target = takeTarget();
      if (target !== null) {
        show2("logs");
        screen?.open(target);
      }
    });
    const cleanup = makeCleanup();
    cleanup.add(() => requests?.stop());
    cleanup.add(() => screen?.stop());
    cleanup.add(unwatch);
    show2("logs");
    return cleanup.run;
  }

  // src/screens/logs/register.ts
  registerScreen({
    hash: "#/logs",
    title: "Logs",
    menu: { label: "Logs", icon: "☰", order: 40 },
    modes: ["browser", "panel"],
    render: draw11
  });

  // src/services/scan-folders.ts
  var CONFIG5 = "/admin/config";
  var SUGGESTED = "/admin/folders/suggested";
  var FOLDERS_EVERY_MS = 5e3;
  function scanDirsOf(config) {
    return list(at(at(config, "local"), "scan_dirs"));
  }
  function readFolder(value) {
    const path = filled(at(value, "path"));
    if (path === null) {
      return void 0;
    }
    const status2 = at(value, "status");
    return {
      path,
      subfolders: at(value, "subfolders") === true,
      source: at(value, "source") === "command_line" ? "command_line" : "file",
      status: typeof status2 === "string" ? status2 : "",
      models: list(at(value, "models")).length
    };
  }
  function readScanFolders(value) {
    const reply = loose(value);
    const config = objectOf(reply.config);
    const settings2 = objectOf(reply.settings);
    if (config === void 0 || settings2 === void 0) {
      return void 0;
    }
    return {
      known: true,
      entries: scanDirsOf(config),
      folders: list(at(settings2["local.scan_dirs"], "folders")).map(readFolder).filter((folder) => folder !== void 0)
    };
  }
  function stagedScanDirs(now) {
    if (!now.dirty || now.review === null || !now.review.pending || now.review.config === null) {
      return null;
    }
    return scanDirsOf(now.review.config);
  }
  function readSuggested(value) {
    const folders = loose(value).folders;
    if (!Array.isArray(folders)) {
      return void 0;
    }
    return folders.filter((folder) => typeof folder === "string" && folder !== "");
  }
  function scanFoldersStore(deps) {
    let asked2 = 0;
    let used = 0;
    const made2 = makeStore(
      { known: false, entries: [], folders: [] },
      () => deps.every(FOLDERS_EVERY_MS, () => ask(false))
    );
    async function ask(fresh) {
      asked2 += 1;
      const mine = asked2;
      const value = await deps.ask(fresh);
      if (value === void 0 || mine < used) {
        return;
      }
      const read2 = readScanFolders(value);
      if (read2 === void 0) {
        deps.unreadable();
        return;
      }
      used = mine;
      made2.set(read2);
    }
    return { ...made2.store, refresh: () => ask(true) };
  }
  var scanFolders = scanFoldersStore({
    ask(fresh) {
      if (fresh) {
        forget(CONFIG5);
      }
      return get(CONFIG5);
    },
    every: (intervalMs, task) => every(intervalMs, task, CONFIG5),
    unreadable: () => notify("error", unreadable(200))
  });
  async function suggestedFolders() {
    const value = await get(SUGGESTED);
    if (value === void 0) {
      return void 0;
    }
    const read2 = readSuggested(value);
    if (read2 === void 0) {
      notify("error", unreadable(200));
    }
    return read2;
  }

  // src/screens/model-folders/edits.ts
  function entryPath(entry) {
    if (typeof entry === "string") {
      return entry;
    }
    const path = at(entry, "path");
    return typeof path === "string" ? path : null;
  }
  function entrySubfolders(entry) {
    return at(entry, "subfolders") === true;
  }
  function windowsPath(path) {
    return /^[A-Za-z]:/.test(path) || path.includes("\\");
  }
  function sameFolder(a, b) {
    const left = a.trim();
    const right = b.trim();
    if (left === right) {
      return true;
    }
    return windowsPath(left) && windowsPath(right) && left.toLowerCase() === right.toLowerCase();
  }
  function placeOf(entries2, index, path) {
    const there = entryPath(entries2[index]);
    if (there !== null && there.trim() === path.trim()) {
      return index;
    }
    const found = entries2.findIndex((entry) => {
      const written = entryPath(entry);
      return written !== null && sameFolder(written, path);
    });
    return found === -1 ? null : found;
  }
  function edited(entries2, edit) {
    if (edit.kind === "add") {
      const path2 = edit.path.trim();
      const listed = entries2.some((entry2) => {
        const written = entryPath(entry2);
        return written !== null && sameFolder(written, path2);
      });
      return path2 === "" || listed ? null : [...entries2, path2];
    }
    const at3 = placeOf(entries2, edit.index, edit.path);
    if (at3 === null) {
      return null;
    }
    const next = [...entries2];
    if (edit.kind === "remove") {
      next.splice(at3, 1);
      return next;
    }
    const entry = entries2[at3];
    const path = entryPath(entry);
    if (path === null || entrySubfolders(entry) === edit.on) {
      return null;
    }
    next[at3] = edit.on ? { path, subfolders: true } : path;
    return next;
  }
  var SCAN_DIRS = ["local", "scan_dirs"];
  function scanDirsChange(edit) {
    return (current) => edited(Array.isArray(current) ? current : [], edit) ?? void 0;
  }

  // src/screens/model-folders/view.ts
  var NOT_APPLIED = "Not applied yet";
  var RUN_ONLY = "For this run only (--scan-dir)";
  var NO_SUGGESTIONS = "No suggestions.";
  var STATUS2 = {
    ok: { label: "OK", tone: "good" },
    missing: { label: "Missing", tone: "bad" },
    permission_denied: { label: "No permission", tone: "bad" },
    unreadable: { label: "Unreadable", tone: "bad" },
    partial: { label: "Partly read", tone: "warn" },
    slow: { label: "Slow", tone: "warn" }
  };
  function statusView(status2) {
    return STATUS2[status2] ?? { label: status2 === "" ? "—" : status2, tone: "plain" };
  }
  function modelsText(count6) {
    return `${count6} model${count6 === 1 ? "" : "s"}`;
  }
  function foldersView(saved, staged, suggested, busy) {
    const rows3 = [];
    const entries2 = staged ?? saved.entries;
    entries2.forEach((entry, index) => {
      const path = entryPath(entry);
      if (path === null) {
        return;
      }
      const effect = saved.folders.find((folder) => sameFolder(folder.path, path));
      rows3.push({
        key: `file:${index}`,
        index,
        path,
        status: effect === void 0 ? null : statusView(effect.status),
        count: effect === void 0 ? "—" : modelsText(effect.models),
        subfolders: entrySubfolders(entry),
        runOnly: false
      });
    });
    saved.folders.filter((folder) => folder.source === "command_line").forEach((folder, at3) => {
      rows3.push({
        key: `run:${at3}`,
        index: null,
        path: folder.path,
        status: statusView(folder.status),
        count: modelsText(folder.models),
        subfolders: folder.subfolders,
        runOnly: true
      });
    });
    const chips = (suggested ?? []).filter((folder) => !rows3.some((row3) => sameFolder(row3.path, folder)));
    return { known: saved.known, rows: rows3, chips, noSuggestions: suggested !== null && chips.length === 0, busy };
  }

  // src/screens/model-folders/controller.ts
  function openModelFolders(sources, show2) {
    let open = true;
    let busy = false;
    let suggested = null;
    const cleanup = makeCleanup();
    const update = () => {
      if (open) {
        show2(foldersView(sources.folders.now(), sources.staged.now(), suggested, busy));
      }
    };
    cleanup.watch(sources.folders, update);
    cleanup.watch(sources.staged, update);
    void sources.suggested().then((found) => {
      suggested = found ?? [];
      update();
    });
    async function stage(edit) {
      if (busy) {
        return false;
      }
      busy = true;
      update();
      let outcome2;
      try {
        outcome2 = await sources.stage(edit);
      } finally {
        busy = false;
      }
      if (outcome2.kind === "refused") {
        sources.notify(outcome2.refusal.message);
        for (const problem of outcome2.refusal.problems) {
          if (problem.message !== "" && problem.message !== outcome2.refusal.message) {
            sources.notify(problem.message);
          }
        }
      } else if (outcome2.kind === "stale") {
        sources.notify(outcome2.message);
      }
      update();
      return outcome2.kind === "staged" || outcome2.kind === "unchanged";
    }
    return {
      addTyped: (typed) => typed.trim() === "" ? Promise.resolve(false) : stage({ kind: "add", path: typed }),
      addChip: (path) => stage({ kind: "add", path }),
      async subfolders(index, path, on) {
        await stage({ kind: "subfolders", index, path, on });
      },
      async remove(index, path) {
        await stage({ kind: "remove", index, path });
      },
      stop() {
        open = false;
        cleanup.run();
      }
    };
  }

  // src/screens/model-folders/add-box.ts
  var ADD_PLACEHOLDER = "Type a folder path";
  function addBox(doc, add) {
    const box = doc.createElement("div");
    box.className = "rv-folders-add";
    const input = doc.createElement("input");
    input.className = "rv-folders-input";
    input.type = "text";
    input.placeholder = ADD_PLACEHOLDER;
    input.setAttribute("aria-label", ADD_PLACEHOLDER);
    input.spellcheck = false;
    input.autocomplete = "off";
    const button14 = doc.createElement("button");
    button14.className = "rv-folders-btn2 rv-folders-addbtn";
    button14.type = "button";
    button14.textContent = "Add";
    box.append(input, button14);
    const submit = () => {
      const typed = input.value;
      void add(typed).then((clear) => {
        if (clear && input.value === typed) {
          input.value = "";
        }
      });
    };
    button14.addEventListener("click", submit);
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter" && !event.isComposing) {
        event.preventDefault();
        submit();
      }
    });
    return {
      box,
      busy(on) {
        button14.disabled = on;
      }
    };
  }

  // src/services/folder-browser.ts
  var FOLDERS = "/admin/folders";
  function folderAddress(path, hidden) {
    return `${FOLDERS}?path=${encodeURIComponent(path)}${hidden ? "&show_hidden=1" : ""}`;
  }
  function readListing(value) {
    const reply = loose(value);
    const current = filled(reply.current);
    if (current === null) {
      return void 0;
    }
    const entries2 = [];
    for (const raw of list(reply.entries)) {
      const entry = loose(raw);
      const name = filled(entry.name);
      if (name !== null) {
        entries2.push({ name, hidden: entry.hidden === true });
      }
    }
    return {
      current,
      parent: filled(reply.parent),
      entries: entries2,
      suggestions: list(reply.suggestions).filter((place2) => typeof place2 === "string" && place2 !== "")
    };
  }
  function insideOf(current, name) {
    if (current.endsWith("\\") || current.endsWith("/")) {
      return `${current}${name}`;
    }
    return `${current}${current.includes("\\") ? "\\" : "/"}${name}`;
  }
  function folderBrowser(deps) {
    return async (path, hidden) => {
      const answer = await deps.send("GET", folderAddress(path, hidden), null);
      if (answer === void 0) {
        return { kind: "none" };
      }
      const read2 = deps.readHere(answer);
      if ("words" in read2) {
        return { kind: "failed", words: read2.words };
      }
      const listing = readListing(read2.json);
      return listing === void 0 ? { kind: "failed", words: unreadable(answer.status) } : { kind: "listed", listing };
    };
  }
  var browseFolder = folderBrowser({ send, readHere });

  // src/screens/model-folders/folder-window.ts
  var THIS_PC = "This PC";
  var NO_FOLDERS = "No folders here";
  function openFolderWindow(sources, show2) {
    let place2 = { kind: "start" };
    let hidden = false;
    let message = null;
    let asking = null;
    let asked2 = 0;
    let using = false;
    let closed = false;
    const update = () => {
      if (closed) {
        return;
      }
      const folders = place2.kind === "folder" ? place2.listing.entries.map((entry) => entry.name) : place2.kind === "places" ? place2.places : [];
      show2({
        where: place2.kind === "folder" ? place2.listing.current : place2.kind === "places" ? THIS_PC : "",
        up: place2.kind === "folder",
        folders,
        empty: place2.kind === "folder" && folders.length === 0,
        hidden: asking?.hidden ?? hidden,
        canUse: place2.kind === "folder" && asking === null && !using,
        message,
        busy: asking !== null
      });
    };
    async function ask(path, withHidden) {
      asked2 += 1;
      const mine = { id: asked2, hidden: withHidden };
      asking = mine;
      update();
      const browsed = await sources.browse(path, withHidden);
      if (closed || asking !== mine) {
        return;
      }
      asking = null;
      if (browsed.kind === "listed") {
        place2 = { kind: "folder", listing: browsed.listing };
        hidden = withHidden;
        message = null;
      } else if (browsed.kind === "failed") {
        message = browsed.words;
      }
      update();
    }
    function close() {
      if (!closed) {
        closed = true;
        sources.closed();
      }
    }
    void ask("", false);
    return {
      up() {
        if (place2.kind !== "folder") {
          return;
        }
        if (place2.listing.parent !== null) {
          void ask(place2.listing.parent, hidden);
          return;
        }
        asking = null;
        place2 = { kind: "places", places: place2.listing.suggestions };
        message = null;
        update();
      },
      open(index) {
        if (place2.kind === "folder") {
          const entry = place2.listing.entries[index];
          if (entry !== void 0) {
            void ask(insideOf(place2.listing.current, entry.name), hidden);
          }
        } else if (place2.kind === "places") {
          const found = place2.places[index];
          if (found !== void 0) {
            void ask(found, hidden);
          }
        }
      },
      showHidden(on) {
        if (place2.kind === "folder") {
          void ask(place2.listing.current, on);
        } else {
          hidden = on;
          update();
        }
      },
      async choose() {
        if (place2.kind !== "folder" || asking !== null || using || closed) {
          return;
        }
        using = true;
        update();
        try {
          await sources.stage(place2.listing.current);
        } finally {
          using = false;
          close();
        }
      },
      cancel: close
    };
  }

  // src/screens/model-folders/folder-window-draw.ts
  var WINDOW_TITLE = "Choose a folder";
  function drawFolderWindow(doc, act) {
    const made2 = (tag, className, text8) => {
      const node = doc.createElement(tag);
      node.className = className;
      if (text8 !== void 0) {
        node.textContent = text8;
      }
      return node;
    };
    const button14 = (className, text8, onClick) => {
      const node = made2("button", className, text8);
      node.type = "button";
      node.addEventListener("click", onClick);
      return node;
    };
    const background = made2("div", "rv-folders-modal-bg");
    const dialog = made2("div", "rv-folders-modal");
    dialog.setAttribute("role", "dialog");
    dialog.setAttribute("aria-modal", "true");
    const title = made2("h3", "rv-folders-modal-title", WINDOW_TITLE);
    title.id = "rv-folders-modal-title";
    dialog.setAttribute("aria-labelledby", title.id);
    const crumbs = made2("div", "rv-folders-crumbs");
    const message = made2("div", "rv-folders-message");
    message.setAttribute("role", "alert");
    message.hidden = true;
    const folders = made2("div", "rv-folders-list");
    const hiddenLabel = made2("label", "rv-folders-hidden");
    const hiddenBox = made2("input", "rv-folders-box");
    hiddenBox.type = "checkbox";
    hiddenBox.addEventListener("change", () => act.showHidden(hiddenBox.checked));
    hiddenLabel.append(hiddenBox, " Show hidden folders");
    const choose2 = button14("rv-folders-btn rv-folders-use", "Use this folder", () => void act.choose());
    choose2.disabled = true;
    const cancel = button14("rv-folders-btn2 rv-folders-cancel", "Cancel", () => act.cancel());
    const actions = made2("div", "rv-folders-actions");
    actions.append(choose2, cancel);
    dialog.append(title, crumbs, message, folders, hiddenLabel, actions);
    background.append(dialog);
    let drawn = "";
    return {
      element: background,
      show(view) {
        crumbs.textContent = view.where;
        message.textContent = view.message ?? "";
        message.hidden = view.message === null;
        hiddenBox.checked = view.hidden;
        choose2.disabled = !view.canUse;
        const list2 = JSON.stringify([view.up, view.folders, view.empty]);
        if (list2 === drawn) {
          return;
        }
        drawn = list2;
        const rows3 = [];
        if (view.up) {
          rows3.push(button14("rv-folders-entry rv-folders-up", "← Up", () => act.up()));
        }
        view.folders.forEach((name, index) => {
          rows3.push(button14("rv-folders-entry", `📁 ${name}`, () => act.open(index)));
        });
        if (view.empty) {
          rows3.push(made2("div", "rv-folders-empty", NO_FOLDERS));
        }
        folders.replaceChildren(...rows3);
      }
    };
  }

  // src/screens/model-folders/draw.ts
  var NOTE5 = "Folders the Gateway looks in for model files you already have. Nothing in them is moved or changed.";
  function rowLine(row3, busy, act) {
    const line3 = element("tr", "rv-folders-row");
    const path = element("td", "rv-folders-path", row3.path);
    if (row3.runOnly) {
      path.append(element("small", "rv-folders-run", RUN_ONLY));
    }
    const state2 = element("td", "rv-folders-state");
    state2.append(
      row3.status === null ? element("span", "rv-folders-pill rv-tone-warn rv-folders-pending", NOT_APPLIED) : element("span", `rv-folders-pill rv-tone-${row3.status.tone}`, row3.status.label)
    );
    const sub = element("td", "rv-folders-subcell");
    const label = element("label", "rv-folders-sub");
    const box = element("input", "rv-folders-box");
    box.type = "checkbox";
    box.checked = row3.subfolders;
    box.disabled = row3.runOnly || busy;
    const index = row3.index;
    if (index !== null) {
      box.addEventListener("change", () => void act()?.subfolders(index, row3.path, box.checked));
    }
    label.append(box, " include subfolders");
    sub.append(label);
    const end = element("td", "rv-folders-r");
    if (index !== null) {
      const remove = element("button", "rv-folders-btn2 rv-folders-remove", "Remove");
      remove.type = "button";
      remove.disabled = busy;
      remove.addEventListener("click", () => void act()?.remove(index, row3.path));
      end.append(remove);
    }
    line3.append(path, state2, element("td", "rv-folders-count", row3.count), sub, end);
    return line3;
  }
  function browseButton(screen, stage) {
    let closeWindow;
    const button14 = element("button", "rv-folders-btn2 rv-folders-browse", "Browse…");
    button14.type = "button";
    button14.addEventListener("click", () => {
      if (closeWindow !== void 0) {
        return;
      }
      let shown3;
      const drawing = drawFolderWindow(screen.ownerDocument, {
        up: () => shown3?.up(),
        open: (index) => shown3?.open(index),
        showHidden: (on) => shown3?.showHidden(on),
        choose: () => shown3?.choose() ?? Promise.resolve(),
        cancel: () => shown3?.cancel()
      });
      screen.append(drawing.element);
      closeWindow = () => shown3?.cancel();
      shown3 = openFolderWindow(
        {
          browse: browseFolder,
          stage,
          closed() {
            drawing.element.remove();
            closeWindow = void 0;
            button14.focus();
          }
        },
        (view) => drawing.show(view)
      );
      drawing.element.querySelector(".rv-folders-cancel")?.focus();
    });
    return { button: button14, close: () => closeWindow?.() };
  }
  function draw12(host) {
    const card3 = element("div", "rv-folders-card");
    const rows3 = element("tbody", "rv-folders-rows");
    const table2 = element("table", "rv-folders-table");
    table2.append(rows3);
    let opened3;
    const act = () => opened3;
    const adding = addBox(host.ownerDocument, (typed) => act()?.addTyped(typed) ?? Promise.resolve(false));
    const chips = element("div", "rv-folders-chips");
    const screen = element("div", "rv-folders-screen");
    const browsing = browseButton(screen, (path) => act()?.addChip(path) ?? Promise.resolve(false));
    adding.box.append(browsing.button);
    card3.append(
      element("h3", "rv-folders-title", "Model folders"),
      element("div", "rv-folders-note", NOTE5),
      table2,
      adding.box,
      element("div", "rv-folders-suggested", "Suggested:"),
      chips
    );
    screen.append(card3);
    host.append(screen);
    let drawn = "";
    const show2 = (view) => {
      adding.busy(view.busy);
      const text8 = JSON.stringify(view);
      if (text8 === drawn) {
        return;
      }
      drawn = text8;
      rows3.replaceChildren(...view.rows.map((row3) => rowLine(row3, view.busy, act)));
      chips.replaceChildren(
        ...view.chips.map((folder) => {
          const chip3 = element("button", "rv-folders-chip", `+ ${folder}`);
          chip3.type = "button";
          chip3.disabled = view.busy;
          chip3.addEventListener("click", () => void act()?.addChip(folder));
          return chip3;
        })
      );
      if (view.noSuggestions) {
        chips.append(element("span", "rv-folders-none", NO_SUGGESTIONS));
      }
    };
    opened3 = openModelFolders(
      {
        folders: scanFolders,
        staged: {
          now: () => stagedScanDirs(changes.now()),
          watch: (watcher) => changes.watch((now) => watcher(stagedScanDirs(now)))
        },
        suggested: suggestedFolders,
        stage: (edit) => settings.stage(SCAN_DIRS, scanDirsChange(edit)),
        notify: (text8) => notify("error", text8)
      },
      show2
    );
    return () => {
      browsing.close();
      opened3?.stop();
    };
  }

  // src/screens/model-folders/register.ts
  registerScreen({
    hash: "#/model-folders",
    title: "Model folders",
    back: "#/local",
    modes: ["browser", "panel"],
    render: draw12
  });

  // src/services/profiles.ts
  var PROFILES = "/admin/profiles";
  var STATUS3 = "/admin/status";
  var CONFIG6 = "/admin/config";
  var PENDING4 = "/admin/config-pending";
  var SWITCH = "/admin/switch-profile";
  var PROFILES_EVERY_MS = 5e3;
  var UNKNOWN = { known: false, inEffect: [], staged: null, localModels: [], speechModels: [], running: null, saved: null };
  function readEntries2(config) {
    if (objectOf(config) === void 0) {
      return void 0;
    }
    return list(at(config, "profile")).flatMap((entry) => {
      const name = filled(at(entry, "name"));
      if (name === null) {
        return [];
      }
      const models = list(at(entry, "models")).filter((model) => typeof model === "string");
      return [{ name, models }];
    });
  }
  function readLocalModels(config) {
    return list(at(config, "local_model")).flatMap((entry) => {
      const name = filled(at(entry, "name"));
      if (name === null) {
        return [];
      }
      return [{ name, source: text(at(entry, "source"), text(at(entry, "path"), "")) }];
    });
  }
  function readSpeechModels(config) {
    return list(at(config, "stt_model")).flatMap((entry) => {
      const name = filled(at(entry, "name"));
      const role = at(entry, "role");
      if (name === null || role !== "interim" && role !== "final") {
        return [];
      }
      return [{ name, role, source: text(at(entry, "source"), "") }];
    });
  }
  function readState(answers3) {
    const names = loose(answers3.profiles).profiles;
    const configAnswer = loose(answers3.config);
    const live2 = readEntries2(configAnswer.config);
    if (!Array.isArray(names) || live2 === void 0 || objectOf(answers3.pending) === void 0) {
      return void 0;
    }
    const pendingAnswer = loose(answers3.pending);
    const pending2 = pendingAnswer.pending === true;
    const stagedConfig = pendingAnswer.config;
    const staged = pending2 ? readEntries2(stagedConfig) ?? null : null;
    const edited2 = staged === null ? configAnswer.config : stagedConfig;
    const inEffect = names.filter((name) => typeof name === "string" && name !== "").map((name) => ({ name, models: live2.find((entry) => entry.name === name)?.models ?? [] }));
    return {
      known: true,
      inEffect,
      staged,
      localModels: readLocalModels(edited2),
      speechModels: readSpeechModels(edited2),
      running: filled(loose(answers3.status).profile),
      saved: filled(loose(pendingAnswer.profile).active_profile)
    };
  }
  function profilesStore(deps) {
    let asked2 = 0;
    let used = 0;
    const made2 = makeStore(UNKNOWN, () => deps.every(PROFILES_EVERY_MS, ask));
    async function ask() {
      asked2 += 1;
      const mine = asked2;
      const [profiles2, config, pending2, status2] = await Promise.all([deps.ask(PROFILES), deps.ask(CONFIG6), deps.ask(PENDING4), deps.ask(STATUS3)]);
      if (profiles2 === void 0 || config === void 0 || pending2 === void 0 || status2 === void 0 || mine < used) {
        return;
      }
      const state2 = readState({ profiles: profiles2, config, pending: pending2, status: status2 });
      if (state2 === void 0) {
        deps.unreadable();
        return;
      }
      used = mine;
      made2.set(state2);
    }
    return { ...made2.store, refresh: ask };
  }
  var profiles = profilesStore({
    ask(route) {
      forget(route);
      return get(route);
    },
    every: (intervalMs, task) => every(intervalMs, task, PROFILES),
    unreadable: () => notify("error", unreadable(200))
  });
  function readSwitch(answer, show2, odd) {
    const value = show2(answer);
    if (answer?.status !== 200 || value === void 0) {
      return { kind: "failed" };
    }
    const restart = loose(value).restart_required;
    if (typeof restart !== "boolean") {
      odd();
      return { kind: "failed" };
    }
    return { kind: "switched", restartRequired: restart };
  }
  async function switchProfile(name) {
    const answer = await send("POST", SWITCH, JSON.stringify({ name }));
    return readSwitch(answer, report, () => notify("error", unreadable(200)));
  }

  // src/screens/profiles/edits.ts
  var PROFILE_LIST = ["profile"];
  function nameProblem(name, taken) {
    if (name === "") {
      return "Give the profile a name.";
    }
    if (name.trim() !== name) {
      return "The name can't start or end with a space.";
    }
    if (name === "." || name === "..") {
      return `The name can't be "." or "..".`;
    }
    if (name.includes("/") || name.includes("\\")) {
      return "The name can't hold / or \\.";
    }
    if (taken.includes(name)) {
      return `There is already a profile called "${name}".`;
    }
    return null;
  }
  function ticked(models, model, on) {
    if (on) {
      return models.includes(model) ? [...models] : [...models, model];
    }
    return models.filter((one) => one !== model);
  }
  function tickedSpeech(models, speech, model, on) {
    const role = speech.find((one) => one.name === model)?.role;
    const of = (wanted) => models.filter((one) => speech.some((known) => known.name === one && known.role === wanted));
    const fast = of("interim");
    const accurate = of("final");
    if (on) {
      if (role === "final" && fast.length === 0) {
        const text8 = `Tick a fast speech model first. ${model} is an accurate one: it only corrects what a fast one has typed, so a profile can't have it on its own.`;
        return { models: [...models], hint: { kind: "stop", text: text8, first: null } };
      }
      const other = (role === "interim" ? fast : accurate)[0];
      if (other !== void 0 && other !== model) {
        const text8 = `A profile has only one ${role === "interim" ? "fast" : "accurate"} speech model, so ${model} takes the place of ${other}.`;
        return { models: models.map((one) => one === other ? model : one), hint: { kind: "info", text: text8, first: null } };
      }
      return { models: ticked(models, model, true), hint: null };
    }
    const first = accurate[0];
    if (role === "interim" && first !== void 0) {
      const another = speech.some((one) => one.role === "interim" && one.name !== model);
      const text8 = `Untick ${first} first. It is the accurate one, and a profile can't have an accurate speech model without a fast one.${another ? " To change the fast one instead, just tick the other fast one." : ""}`;
      return { models: [...models], hint: { kind: "stop", text: text8, first } };
    }
    return { models: ticked(models, model, false), hint: null };
  }
  function profileChange(edit) {
    let missing = false;
    return {
      change(current) {
        missing = false;
        const entries2 = Array.isArray(current) ? current : [];
        if (edit.kind === "add") {
          return [...entries2, { name: edit.name, models: [...edit.models] }];
        }
        const name = edit.kind === "change" ? edit.from : edit.name;
        const place2 = entries2.findIndex((entry) => at(entry, "name") === name);
        const found = entries2[place2];
        if (place2 === -1 || found === null || typeof found !== "object") {
          missing = true;
          return void 0;
        }
        if (edit.kind === "remove") {
          const left = entries2.filter((_2, index) => index !== place2);
          return left.length === 0 ? null : left;
        }
        const next = { ...found, name: edit.name, models: [...edit.models] };
        if (JSON.stringify(next) === JSON.stringify(found)) {
          return void 0;
        }
        return entries2.map((entry, index) => index === place2 ? next : entry);
      },
      missing: () => missing
    };
  }

  // src/screens/profiles/view.ts
  var NOTE6 = "A profile is the set of models loaded when the Gateway starts. Models can still be loaded and unloaded while it runs.";
  var NO_MODELS = "No models: nothing loads when the Gateway starts with this profile.";
  var APPLY_FIRST = "Apply first: the Gateway and Workshop don't know this profile yet, so it can't be activated.";
  var NEXT_START_LIST = "The new list is used from the next start after you apply.";
  var READING2 = "Still reading the models…";
  var TICK_NOTE = "Online models can't be in a profile: they need no loading.";
  var SPEECH_NEXT_START = "Changes to speech models take effect the next time the Gateway starts.";
  var SPEECH_GROUP = "Speech models, for dictation";
  var SPEECH_GROUP_NOTE = "At most one fast and one accurate one. An accurate one needs a fast one; a fast one alone does both jobs. The small grey word is the role's name in the settings file.";
  var WAITING = {
    new: "New, not applied yet",
    changed: "Changed, not applied yet",
    renamed: "Renamed, not applied yet",
    removed: "Removed when you apply"
  };
  function sameModels(one, other) {
    return JSON.stringify(one.models) === JSON.stringify(other.models);
  }
  function placed(state2) {
    const live2 = state2.inEffect;
    const staged = state2.staged;
    if (staged === null) {
      return live2.map((entry) => ({ entry, kind: "live", was: null }));
    }
    const stagedNames = new Set(staged.map((entry) => entry.name));
    const renamedFrom = /* @__PURE__ */ new Set();
    const shown3 = staged.map((entry, index) => {
      const same = live2.find((one) => one.name === entry.name);
      if (same !== void 0) {
        return { entry, kind: sameModels(same, entry) ? "live" : "changed", was: null };
      }
      const there = live2[index];
      if (there !== void 0 && !stagedNames.has(there.name) && sameModels(there, entry)) {
        renamedFrom.add(there.name);
        return { entry, kind: "renamed", was: there.name };
      }
      return { entry, kind: "new", was: null };
    });
    const removed = live2.filter((entry) => !stagedNames.has(entry.name) && !renamedFrom.has(entry.name)).map((entry) => ({ entry, kind: "removed", was: null }));
    return [...shown3, ...removed];
  }
  function cards(state2) {
    const local = new Set(state2.localModels.map((model) => model.name));
    const speech = new Set(state2.speechModels.map((model) => model.name));
    return placed(state2).map(({ entry, kind: kind2, was }) => {
      const inEffect = kind2 === "new" ? null : was ?? entry.name;
      const active = inEffect !== null && inEffect === state2.running;
      const next = inEffect !== null && inEffect === state2.saved && state2.saved !== state2.running;
      const hidden = active && state2.saved === state2.running || next;
      let hint = null;
      if (kind2 === "new" || kind2 === "renamed") {
        hint = APPLY_FIRST;
      } else if (kind2 === "changed" && active) {
        hint = NEXT_START_LIST;
      }
      return {
        name: entry.name,
        kind: kind2,
        was,
        waiting: kind2 === "live" ? null : WAITING[kind2],
        active,
        next,
        activate: hidden ? null : kind2 === "live" ? "on" : "greyed",
        target: inEffect ?? entry.name,
        edit: kind2 !== "removed",
        hint,
        models: entry.models.map((name) => ({ name, tag: local.has(name) ? "local" : speech.has(name) ? "speech" : null })),
        noModels: entry.models.length === 0 ? NO_MODELS : null
      };
    });
  }
  function danglingWarning(state2) {
    const saved = state2.saved;
    if (!state2.known || saved === null || state2.inEffect.some((entry) => entry.name === saved)) {
      return null;
    }
    return `The Gateway will start with no profile next time: there is no profile called "${saved}" any more. Activate one to choose.`;
  }
  function speechTicks(state2, models, first) {
    const ticked2 = state2.speechModels.filter((model) => models.includes(model.name));
    const hasFast = ticked2.some((model) => model.role === "interim");
    const hasAccurate = ticked2.some((model) => model.role === "final");
    return state2.speechModels.map((model) => {
      const on = ticked2.includes(model);
      const fast = model.role === "interim";
      return {
        name: model.name,
        source: model.source,
        on,
        role: model.role,
        label: fast ? "Fast:" : "Accurate:",
        does: !fast ? "corrects afterwards" : on && !hasAccurate ? "types while you speak, and corrects afterwards too" : "types while you speak",
        dim: !fast && !hasFast,
        first: model.name === first
      };
    });
  }
  function editView(state2, draft, hint = null) {
    const shownTicked = draft.models.filter((model) => state2.localModels.some((local) => local.name === model));
    const startsWith = draft.live !== null && draft.live === state2.saved;
    const typed = draft.name.trim() === "" ? "…" : draft.name.trim();
    return {
      title: draft.orig === null ? "New profile" : `Edit "${draft.orig}"`,
      reading: !state2.known,
      error: draft.error,
      ticks: state2.localModels.map((model) => {
        const at3 = shownTicked.indexOf(model.name);
        return { name: model.name, source: model.source, order: at3 === -1 ? null : at3 + 1 };
      }),
      speech: speechTicks(state2, draft.models, hint?.first ?? null),
      hint,
      tickNote: state2.speechModels.length === 0 ? TICK_NOTE : `${TICK_NOTE} ${SPEECH_NEXT_START}`,
      warning: startsWith && draft.name !== draft.live ? `This is the profile the Gateway starts with. After you apply the new name, the next start finds no profile called "${draft.live ?? ""}" and starts with no profile, unless you activate "${typed}" after applying.` : null,
      canRemove: draft.orig !== null,
      question: draft.asking && draft.orig !== null ? `Remove the profile "${draft.orig}"? It waits in the orange bar until you apply.` : null,
      questionWarning: draft.asking && startsWith ? "It is the profile the Gateway starts with: after you apply, the next start loads no profile unless you activate another one." : null
    };
  }

  // src/screens/profiles/controller.ts
  var STALE_WORDS = STALE;
  function restartAfterSwitch(name, restartRequired, applyNeedsRestart) {
    if (restartRequired) {
      return `Restart the Gateway to start profile ${name}.`;
    }
    return applyNeedsRestart ? RESTART_NOTICE : null;
  }
  function openProfiles(sources, show2) {
    let open = true;
    let busy = false;
    let draft = null;
    let hint = null;
    let key = 0;
    let warned = null;
    const update = () => {
      if (!open) {
        return;
      }
      const state2 = sources.profiles.now();
      show2({
        known: state2.known,
        cards: cards(state2),
        edit: draft === null ? null : { ...editView(state2, draft, hint), key, name: draft.name },
        busy
      });
    };
    const cleanup = makeCleanup();
    cleanup.watch(sources.profiles, (state2) => {
      const warning = danglingWarning(state2);
      if (warning !== null && warning !== warned) {
        sources.notify(warning);
      }
      warned = warning;
      update();
    });
    const opened3 = (next) => {
      key += 1;
      draft = next;
      hint = null;
      update();
    };
    async function stage(edit) {
      if (busy) {
        return;
      }
      busy = true;
      update();
      let done;
      try {
        done = await sources.stage(edit);
      } finally {
        busy = false;
        update();
      }
      const { outcome: outcome2 } = done;
      if (outcome2.kind === "refused") {
        sources.notify(outcome2.refusal.message);
        for (const problem of outcome2.refusal.problems) {
          if (problem.message !== "" && problem.message !== outcome2.refusal.message) {
            sources.notify(problem.message);
          }
        }
      } else if (outcome2.kind === "stale") {
        sources.notify(outcome2.message);
      } else if (done.missing) {
        sources.notify(STALE_WORDS);
      } else if (outcome2.kind === "staged" || outcome2.kind === "unchanged") {
        draft = null;
        void sources.refresh();
      }
      update();
    }
    return {
      newProfile() {
        if (draft === null) {
          opened3({ orig: null, live: null, name: "", models: [], error: null, asking: false });
        }
      },
      edit(name) {
        const card3 = cards(sources.profiles.now()).find((one) => one.name === name && one.edit);
        if (card3 === void 0 || draft !== null) {
          return;
        }
        const live2 = card3.kind === "new" ? null : card3.was ?? card3.name;
        opened3({ orig: card3.name, live: live2, name: card3.name, models: card3.models.map((model) => model.name), error: null, asking: false });
      },
      cancel() {
        draft = null;
        update();
      },
      typeName(text8) {
        if (draft !== null) {
          draft = { ...draft, name: text8, error: null };
          update();
        }
      },
      tick(model, on) {
        if (draft === null) {
          return;
        }
        const speech = sources.profiles.now().speechModels;
        const done = speech.some((one) => one.name === model) ? tickedSpeech(draft.models, speech, model, on) : { models: ticked(draft.models, model, on), hint: null };
        draft = { ...draft, models: done.models };
        hint = done.hint;
        update();
      },
      async save() {
        if (draft === null || !sources.profiles.now().known) {
          return;
        }
        const orig = draft.orig;
        const taken = cards(sources.profiles.now()).filter((card3) => card3.kind !== "removed" && card3.name !== orig).map((card3) => card3.name);
        const problem = nameProblem(draft.name, taken);
        if (problem !== null) {
          draft = { ...draft, error: problem };
          update();
          return;
        }
        const { name, models } = draft;
        await stage(orig === null ? { kind: "add", name, models } : { kind: "change", from: orig, name, models });
      },
      askRemove() {
        if (draft !== null && draft.orig !== null) {
          draft = { ...draft, asking: true };
          update();
        }
      },
      cancelRemove() {
        if (draft !== null) {
          draft = { ...draft, asking: false };
          update();
        }
      },
      async remove() {
        if (draft?.orig === null || draft?.orig === void 0 || !draft.asking) {
          return;
        }
        await stage({ kind: "remove", name: draft.orig });
      },
      async activate(name) {
        if (busy) {
          return;
        }
        busy = true;
        update();
        let outcome2;
        try {
          outcome2 = await sources.switchTo(name);
        } finally {
          busy = false;
          update();
        }
        if (outcome2.kind === "switched") {
          sources.restart(restartAfterSwitch(name, outcome2.restartRequired, sources.applyNeedsRestart()));
        }
        await sources.refresh();
        update();
      },
      stop() {
        open = false;
        cleanup.run();
      }
    };
  }

  // src/screens/profiles/draw-panel.ts
  function button11(className, words, run) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.addEventListener("click", run);
    return made2;
  }
  function tickBox(on, busy, run) {
    const check = element("input", "rv-profiles-tick-box");
    check.type = "checkbox";
    check.checked = on;
    check.disabled = busy;
    check.addEventListener("change", () => {
      run(check.checked);
      if (check.isConnected) {
        check.checked = on;
      }
    });
    return check;
  }
  function speechLine(row3, busy, tick) {
    const classes = ["rv-profiles-tick", "rv-profiles-speech-tick"];
    if (row3.dim) {
      classes.push("rv-dim");
    }
    if (row3.first) {
      classes.push("rv-first");
    }
    const line3 = element("label", classes.join(" "));
    const words = element("span", "rv-profiles-tick-name", row3.name);
    if (row3.source !== "") {
      words.append(element("small", "rv-profiles-tick-source", row3.source));
    }
    const role = element("span", "rv-profiles-role");
    role.append(element("b", "rv-profiles-role-label", row3.label), ` ${row3.does}`, element("code", "rv-profiles-role-word", row3.role));
    line3.append(tickBox(row3.on, busy, (on) => tick(row3.name, on)), words, role);
    return line3;
  }
  function makePanel(first, acts) {
    const panel = element("div", "rv-profiles-panel");
    const title = element("h3", "rv-profiles-panel-title");
    const nameLabel = element("label", "rv-profiles-flabel", "Name");
    const box = element("input", "rv-profiles-name-box");
    box.type = "text";
    box.placeholder = "for example writing";
    box.value = first.name;
    box.setAttribute("aria-label", "Name");
    box.addEventListener("input", () => acts.typeName(box.value));
    box.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        acts.save();
      }
    });
    nameLabel.append(box);
    const error = element("div", "rv-profiles-error");
    error.setAttribute("role", "alert");
    const ticksLabel = element("div", "rv-profiles-flabel rv-profiles-ticks-label", "Models loaded when the Gateway starts with this profile (in this order)");
    const ticks = element("div", "rv-profiles-ticks");
    const hint = element("div", "rv-profiles-speech-hint");
    hint.setAttribute("role", "status");
    const tickNote = element("div", "rv-profiles-ticknote");
    const warning = element("div", "rv-profiles-warn");
    const confirm = element("div", "rv-profiles-confirm");
    const question4 = element("span", "rv-profiles-question");
    const questionWarning = element("div", "rv-profiles-question-warn");
    const yes = button11("rv-profiles-danger rv-profiles-remove-yes", "Remove", acts.remove);
    const no = button11("rv-profiles-btn rv-profiles-remove-no", "Cancel", acts.cancelRemove);
    const confirmButtons = element("div", "rv-profiles-confirm-btns");
    confirmButtons.append(yes, no);
    confirm.append(question4, questionWarning, confirmButtons);
    const save2 = button11("rv-profiles-activate rv-profiles-save", "Save", acts.save);
    const cancel = button11("rv-profiles-btn rv-profiles-cancel", "Cancel", acts.cancel);
    const remove = button11("rv-profiles-danger rv-profiles-remove", "Remove profile", acts.askRemove);
    const buttons = element("div", "rv-profiles-panel-btns");
    buttons.append(save2, cancel, element("span", "rv-profiles-grow"), remove);
    panel.append(title, nameLabel, error, ticksLabel, ticks, hint, tickNote, warning, confirm, buttons);
    let drawnTicks = "";
    return {
      element: panel,
      key: first.key,
      show(view, busy) {
        title.textContent = view.title;
        error.textContent = view.error ?? "";
        error.hidden = view.error === null;
        hint.textContent = view.hint?.text ?? "";
        hint.hidden = view.hint === null;
        hint.classList.toggle("rv-stop", view.hint?.kind === "stop");
        tickNote.textContent = view.tickNote;
        warning.textContent = view.warning ?? "";
        warning.hidden = view.warning === null;
        question4.textContent = view.question ?? "";
        questionWarning.textContent = view.questionWarning ?? "";
        questionWarning.hidden = view.questionWarning === null;
        confirm.hidden = view.question === null;
        remove.hidden = !view.canRemove;
        for (const control of [save2, remove, yes]) {
          control.disabled = busy;
        }
        save2.disabled = busy || view.reading;
        const tickText = JSON.stringify([view.ticks, view.speech, busy, view.reading]);
        if (tickText !== drawnTicks) {
          drawnTicks = tickText;
          ticks.replaceChildren(
            ...view.ticks.map((tick) => {
              const line3 = element("label", "rv-profiles-tick");
              const check = tickBox(tick.order !== null, busy, (on) => acts.tick(tick.name, on));
              const words = element("span", "rv-profiles-tick-name", tick.name);
              if (tick.source !== "") {
                words.append(element("small", "rv-profiles-tick-source", tick.source));
              }
              line3.append(check, words, element("span", "rv-profiles-tick-order", tick.order === null ? "" : `${tick.order}.`));
              return line3;
            })
          );
          if (view.reading) {
            ticks.append(element("div", "rv-profiles-tick-none rv-profiles-reading", READING2));
          } else if (view.ticks.length === 0) {
            ticks.append(element("div", "rv-profiles-tick-none", "No local models yet."));
          }
          if (view.speech.length > 0) {
            const group = element("div", "rv-profiles-sgroup");
            const heading2 = element("div", "rv-profiles-tgroup", SPEECH_GROUP);
            heading2.append(element("span", "rv-profiles-tgroup-note", SPEECH_GROUP_NOTE));
            group.append(heading2, ...view.speech.map((row3) => speechLine(row3, busy, acts.tick)));
            ticks.append(group);
          }
        }
      }
    };
  }

  // src/screens/profiles/draw.ts
  function cardLine(card3, busy, act) {
    const classes = ["rv-profiles-card"];
    if (card3.active) {
      classes.push("rv-active");
    }
    if (card3.waiting !== null) {
      classes.push("rv-waiting");
    }
    if (card3.kind === "removed") {
      classes.push("rv-removed");
    }
    const box = element("div", classes.join(" "));
    box.dataset["profile"] = card3.name;
    const head2 = element("div", "rv-profiles-head");
    const name = element("div", "rv-profiles-name");
    name.append(element("span", "rv-profiles-nm", card3.name));
    if (card3.active) {
      name.append(element("span", "rv-profiles-active", "Active"));
    }
    if (card3.next) {
      name.append(element("span", "rv-profiles-next", "Starts next time"));
    }
    if (card3.waiting !== null) {
      name.append(element("span", "rv-profiles-wait", card3.waiting));
    }
    if (card3.was !== null) {
      name.append(element("span", "rv-profiles-was", `was ${card3.was}`));
    }
    const actions = element("div", "rv-profiles-actions");
    if (card3.activate !== null) {
      const activate = element("button", "rv-profiles-activate", "Activate");
      activate.type = "button";
      activate.disabled = busy || card3.activate === "greyed";
      activate.addEventListener("click", () => void act()?.activate(card3.target));
      actions.append(activate);
    }
    if (card3.edit) {
      const edit = element("button", "rv-profiles-btn rv-profiles-edit", "Edit");
      edit.type = "button";
      edit.disabled = busy;
      edit.addEventListener("click", () => act()?.edit(card3.name));
      actions.append(edit);
    }
    head2.append(name, actions);
    box.append(head2);
    if (card3.hint !== null) {
      box.append(element("div", "rv-profiles-hint", card3.hint));
    }
    if (card3.noModels !== null) {
      box.append(element("div", "rv-profiles-nomodels", card3.noModels));
    } else {
      const models = element("div", "rv-profiles-models");
      models.append(
        ...card3.models.map((model) => {
          const chip3 = element("span", "rv-profiles-pm");
          chip3.append(element("span", "rv-profiles-pm-logo", model.name.slice(0, 2)), element("span", "rv-profiles-pm-name", model.name));
          if (model.tag !== null) {
            chip3.append(element("span", "rv-profiles-pm-tag", model.tag));
          }
          return chip3;
        })
      );
      box.append(models);
    }
    return box;
  }
  function draw13(host) {
    const screen = element("div", "rv-profiles-screen");
    const top = element("div", "rv-profiles-top");
    const add = element("button", "rv-profiles-new", "＋ New profile");
    add.type = "button";
    top.append(element("h1", "rv-profiles-title", "Profiles"), add);
    const panelHost = element("div", "rv-profiles-panel-host");
    const list2 = element("div", "rv-profiles-list");
    screen.append(top, element("p", "rv-profiles-note", NOTE6), panelHost, list2);
    host.append(screen);
    let opened3;
    const act = () => opened3;
    add.addEventListener("click", () => act()?.newProfile());
    let panel = null;
    let drawn = "";
    const show2 = (view) => {
      add.disabled = view.edit !== null || view.busy;
      if (view.edit === null) {
        panel?.element.remove();
        panel = null;
      } else {
        if (panel === null || panel.key !== view.edit.key) {
          panel?.element.remove();
          panel = makePanel(view.edit, {
            typeName: (text9) => act()?.typeName(text9),
            tick: (model, on) => act()?.tick(model, on),
            save: () => void act()?.save(),
            cancel: () => act()?.cancel(),
            askRemove: () => act()?.askRemove(),
            cancelRemove: () => act()?.cancelRemove(),
            remove: () => void act()?.remove()
          });
          panelHost.append(panel.element);
          panel.show(view.edit, view.busy);
          panel.element.querySelector(".rv-profiles-name-box")?.focus();
        } else {
          panel.show(view.edit, view.busy);
        }
      }
      const text8 = JSON.stringify([view.cards, view.busy]);
      if (text8 === drawn) {
        return;
      }
      drawn = text8;
      list2.replaceChildren(...view.cards.map((card3) => cardLine(card3, view.busy, act)));
    };
    opened3 = openProfiles(
      {
        profiles,
        refresh: () => profiles.refresh(),
        async stage(edit) {
          const made2 = profileChange(edit);
          const outcome2 = await settings.stage(PROFILE_LIST, (current) => made2.change(current));
          return { outcome: outcome2, missing: made2.missing() };
        },
        switchTo: switchProfile,
        applyNeedsRestart: () => changes.now().restart,
        restart: (text8) => text8 === null ? clearRestart() : setRestart(text8),
        notify: (text8) => notify("error", text8)
      },
      show2
    );
    return () => opened3?.stop();
  }

  // src/screens/profiles/register.ts
  registerScreen({
    hash: "#/profiles",
    title: "Profiles",
    menu: { label: "Profiles", icon: "☺", order: 30 },
    modes: ["browser", "panel"],
    render: draw13
  });

  // src/services/sheet-read.ts
  var ID = /^[A-Za-z0-9_-]+$/;
  function readModel(value) {
    const id = filled(at(value, "id"));
    if (id === null) {
      return void 0;
    }
    return {
      id,
      displayName: filled(at(value, "display_name")) ?? id,
      family: filled(at(value, "family")),
      variantOf: filled(at(value, "variant_of")),
      variant: filled(at(value, "variant")),
      kind: filled(at(value, "kind")) ?? "chat",
      context: positive(at(value, "context_window")),
      releasedAt: filled(at(value, "released_at")),
      images: at(value, "images") === true,
      pdf: at(value, "pdf_input") === true,
      audio: at(value, "audio_input") === true,
      tools: at(value, "tool_calling") === true,
      thinking: at(at(value, "thinking"), "supported") === true
    };
  }
  function readProvider(name, value) {
    if (!ID.test(name) || objectOf(value) === void 0) {
      return void 0;
    }
    return {
      name,
      displayName: filled(at(value, "display_name")) ?? name,
      tier: text(at(value, "tier"), ""),
      status: text(at(value, "status"), ""),
      openaiBaseUrl: filled(at(value, "openai_base_url")),
      models: list(at(value, "models")).map(readModel).filter((model) => model !== void 0)
    };
  }
  function readSheet(value) {
    const providers = objectOf(at(value, "providers"));
    if (providers === void 0) {
      return void 0;
    }
    return {
      generatedAt: filled(at(value, "generated_at")),
      providers: Object.entries(providers).map(([name, provider]) => readProvider(name, provider)).filter((provider) => provider !== void 0)
    };
  }

  // src/services/sheet.ts
  var CLOUD_MODELS = "/admin/cloud-models";
  var REFRESH = "/admin/cloud-models/refresh";
  var LOADING_EVERY_MS = 1e3;
  function readAnswer2(answer) {
    if (answer !== void 0 && answer.status >= 200 && answer.status < 300) {
      const sheet2 = readSheet(jsonBody(answer));
      return sheet2 === void 0 ? "unreadable" : { sheet: sheet2 };
    }
    const refusal = readRefusal(answer);
    return refusal === void 0 ? void 0 : { code: refusal.code, message: refusal.message };
  }
  function sheetStore(deps) {
    let fresh = true;
    let refreshing;
    const made2 = makeStore({ phase: "unknown", sheet: null, message: null, refreshing: false }, () => {
      fresh = true;
      return deps.every(LOADING_EVERY_MS, async () => {
        const phase = made2.store.now().phase;
        if (fresh || phase === "unknown" || phase === "loading") {
          fresh = false;
          await ask();
        }
      });
    });
    const change2 = (next) => made2.set({ ...made2.store.now(), ...next });
    async function ask() {
      const answer = await deps.send("GET", CLOUD_MODELS, null);
      const read2 = readAnswer2(answer);
      if (read2 === void 0) {
        deps.report(answer);
      } else if (read2 === "unreadable") {
        deps.notify("error", unreadable(answer?.status ?? 0));
      } else if ("sheet" in read2) {
        change2({ phase: "ready", sheet: read2.sheet, message: null });
      } else if (made2.store.now().sheet !== null) {
      } else if (read2.code === "cloud_models_loading") {
        change2({ phase: "loading" });
      } else if (read2.code === "cloud_models_unavailable") {
        change2({ phase: "missing", message: read2.message });
      } else {
        deps.report(answer);
      }
    }
    async function refresh() {
      change2({ refreshing: true });
      try {
        const answer = await deps.send("POST", REFRESH, null);
        const read2 = readAnswer2(answer);
        if (read2 === void 0) {
          deps.report(answer);
        } else if (read2 === "unreadable") {
          deps.notify("error", unreadable(answer?.status ?? 0));
        } else if ("sheet" in read2) {
          change2({ phase: "ready", sheet: read2.sheet, message: null });
        } else {
          deps.notify("error", read2.message);
        }
      } finally {
        refreshing = void 0;
        change2({ refreshing: false });
      }
    }
    return {
      ...made2.store,
      refresh() {
        refreshing ??= refresh();
        return refreshing;
      }
    };
  }
  var sheet = sheetStore({
    send,
    report,
    every: (intervalMs, task) => every(intervalMs, task, CLOUD_MODELS),
    notify
  });

  // src/core/logos.ts
  var LIST_SIZE = 24;
  var PANEL_SIZE = 32;
  var LOGOS = {
    openai: { tile: "light" },
    baidu: { tile: "light" },
    openrouter: { tile: "dark" },
    mistral: { tile: "dark" },
    elevenlabs: { tile: "dark" },
    deepgram: { tile: "dark" },
    soniox: { tile: "dark", rounded: true }
  };
  function letters(shown3, name = "") {
    for (const text8 of [shown3, name]) {
      const found = text8.match(/[\p{L}\p{N}]/gu);
      if (found !== null) {
        return found.slice(0, 2).join("").toUpperCase();
      }
    }
    return "";
  }
  function markOf(name, displayName) {
    const logo = Object.hasOwn(LOGOS, name) ? LOGOS[name] : void 0;
    if (logo !== void 0) {
      return { kind: "logo", file: `icons/providers/${name}.svg`, tile: logo.tile, rounded: logo.rounded === true };
    }
    return { kind: "letters", text: letters(displayName, name) };
  }

  // src/screens/providers/view.ts
  var LOADING2 = "Loading the cloud model sheet…";
  var REFRESH2 = "Refresh";
  var REFRESHING2 = "Refreshing…";
  var SELECT_TITLE = "Select a provider";
  var SELECT_TEXT = "Pick a provider on the left to see its models and add it.";
  var NOTHING_CHOSEN = { title: SELECT_TITLE, text: SELECT_TEXT };
  function kindsHad(provider) {
    return kindsOf(provider.models);
  }
  function modelRow(model, label, snapshot, provider, effect, choices, snapshots) {
    const added = isAdded(provider, model.id, effect.rows);
    return {
      id: model.id,
      label,
      snapshot,
      kind: kindWord(model.kind),
      date: model.releasedAt,
      context: contextLabel(model.context),
      abilities: abilities(model),
      added,
      ticked: !added && choices.ticked.includes(model.id),
      snapshots,
      open: snapshots > 0 && choices.open.includes(model.id)
    };
  }
  function panelView(provider, effect, choices) {
    const kinds = kindsHad(provider);
    const kind2 = choices.kind !== null && kinds.includes(choices.kind) ? choices.kind : choices.bucket !== null && kinds.includes(choices.bucket) ? choices.bucket : kinds[0] ?? null;
    const families = familiesOf(visibleModels(provider.models, kind2, null));
    const family = choices.family !== null && families.includes(choices.family) ? choices.family : null;
    const ticked2 = new Set(
      provider.models.filter((model) => choices.ticked.includes(model.id) && !isAdded(provider.name, model.id, effect.rows)).map((model) => model.id)
    );
    let rows3 = null;
    if (provider.models.length > 0) {
      rows3 = [];
      for (const group of groupSnapshots(visibleModels(provider.models, kind2, family))) {
        const top = modelRow(group.model, group.model.displayName, false, provider.name, effect, choices, group.snapshots.length);
        rows3.push(top);
        if (top.open) {
          rows3.push(...group.snapshots.map((one) => modelRow(one, one.label, true, provider.name, effect, choices, 0)));
        }
      }
    }
    return {
      name: provider.name,
      displayName: provider.displayName,
      mark: markOf(provider.name, provider.displayName),
      tier: provider.tier,
      tierWord: tierWord(provider.tier),
      count: modelCount(provider.models.length),
      live: liveWord(provider.status),
      staleNote: liveWord(provider.status) === "stale" ? STALE_NOTE : null,
      kinds: kinds.map((one) => ({ kind: one, label: kindWord(one) })),
      kind: kind2,
      allFamilies: ALL_FAMILIES,
      families,
      family,
      add: addSelectedLabel(ticked2.size, provider.models.length),
      canAdd: ticked2.size > 0 && choices.busy !== true,
      keySet: keySet(provider.name, effect.rows),
      remove: canRemove(provider.name, effect.rows, choices.staged ?? null),
      question: choices.asking === true ? removeQuestion(provider.displayName, effect.rows.find((one) => one.id === provider.name)?.models.length ?? 0) : null,
      keyBox: choices.entering === true ? { label: keyLabel(provider.displayName), placeholder: keyPlaceholder(provider.displayName), note: KEY_NOTE, message: choices.keyMessage ?? null } : null,
      message: choices.message ?? null,
      busy: choices.busy === true,
      rows: rows3
    };
  }
  function providersView(sheet2, effect, choices) {
    const refresh = {
      label: sheet2.refreshing ? REFRESHING2 : REFRESH2,
      enabled: !sheet2.refreshing && (sheet2.phase === "ready" || sheet2.phase === "missing")
    };
    const base = {
      phase: sheet2.phase,
      note: sheet2.phase === "unknown" || sheet2.phase === "loading" ? LOADING2 : null,
      message: sheet2.phase === "missing" ? sheet2.message : null,
      generated: null,
      refresh,
      chips: [],
      head: "",
      rows: [],
      empty: null,
      panel: null
    };
    if (sheet2.phase !== "ready" || sheet2.sheet === null) {
      return base;
    }
    const offered = sheet2.sheet.providers.filter((provider) => offerOf(provider, effect.supported) === "offered");
    const counts = kindCounts(offered.map(kindsHad));
    const chips = KINDS.map((chip3) => ({ kind: chip3.kind, label: chip3.label, count: counts[chip3.kind ?? "all"] ?? 0, on: chip3.kind === choices.bucket }));
    const bucket = choices.bucket;
    const shown3 = offered.filter((provider) => bucket === null || kindsHad(provider).includes(bucket));
    const chosen = offered.find((provider) => provider.name === choices.selected);
    return {
      ...base,
      generated: generatedLabel(sheet2.sheet.generatedAt),
      chips,
      head: shown3.length === 1 ? "1 provider" : `${shown3.length} providers`,
      rows: shown3.map((provider) => ({
        name: provider.name,
        displayName: provider.displayName,
        mark: markOf(provider.name, provider.displayName),
        tier: provider.tier,
        tierWord: tierWord(provider.tier),
        count: modelCount(provider.models.length),
        stale: liveWord(provider.status) === "stale",
        noModels: provider.models.length === 0,
        selected: provider.name === chosen?.name
      })),
      empty: shown3.length === 0 ? `No providers serve ${chips.find((chip3) => chip3.on)?.label ?? "All"} yet.` : null,
      panel: chosen === void 0 ? null : panelView(chosen, effect, choices)
    };
  }

  // src/screens/providers/controller.ts
  function openProviders(sources, show2) {
    let open = true;
    let bucket = null;
    let selected = null;
    let kind2 = null;
    let family = null;
    const ticks = /* @__PURE__ */ new Map();
    let opened3 = /* @__PURE__ */ new Set();
    let entering = false;
    let keyMessage = null;
    let message = null;
    let asking = false;
    let busy = false;
    let view;
    const cleanup = makeCleanup();
    const update = () => {
      if (!open) {
        return;
      }
      const choices = {
        bucket,
        selected,
        kind: kind2,
        family,
        ticked: [...selected === null ? [] : ticks.get(selected) ?? []],
        open: [...opened3],
        staged: sources.staged.now() ?? null,
        entering,
        keyMessage,
        message,
        asking,
        busy
      };
      view = providersView(sources.sheet.now(), sources.endpoints.now(), choices);
      show2(view);
    };
    cleanup.watch(sources.sheet, update);
    cleanup.watch(sources.endpoints, update);
    cleanup.watch(sources.staged, update);
    const settle = () => {
      entering = false;
      keyMessage = null;
      message = null;
      asking = false;
    };
    const chosen = () => {
      const provider = sources.sheet.now().sheet?.providers.find((one) => one.name === selected);
      return provider === void 0 ? void 0 : { provider, ticked: [...ticks.get(provider.name) ?? []] };
    };
    async function alone(run) {
      if (busy || !open) {
        return void 0;
      }
      busy = true;
      update();
      try {
        return await run();
      } catch {
        return { kind: "failed" };
      } finally {
        busy = false;
      }
    }
    async function stage(id, body) {
      const outcome2 = await alone(() => sources.connect(id, body));
      if (outcome2 === void 0) {
        return void 0;
      }
      if (selected === id) {
        keyMessage = null;
      }
      if (outcome2.kind === "staged") {
        ticks.delete(id);
        if (selected === id) {
          settle();
        }
      } else if (outcome2.kind !== "failed") {
        const words = outcome2.kind === "stale" ? outcome2.message : outcome2.refusal.message;
        if (entering && selected === id) {
          keyMessage = words;
        } else {
          sources.notify(words);
        }
      }
      update();
      return outcome2;
    }
    return {
      bucket(next) {
        bucket = next;
        update();
      },
      choose(name) {
        if (name !== selected) {
          settle();
          selected = name;
          kind2 = null;
          family = null;
          opened3 = /* @__PURE__ */ new Set();
        }
        update();
      },
      kind(next) {
        kind2 = next;
        family = null;
        update();
      },
      family(next) {
        family = next;
        update();
      },
      tick(id, on) {
        if (selected === null) {
          return;
        }
        const own3 = ticks.get(selected) ?? /* @__PURE__ */ new Set();
        if (on) {
          own3.add(id);
        } else {
          own3.delete(id);
        }
        ticks.set(selected, own3);
        update();
      },
      snapshots(id) {
        if (!opened3.delete(id)) {
          opened3.add(id);
        }
        update();
      },
      refresh() {
        if (open && view?.refresh.enabled === true) {
          sources.refresh();
        }
      },
      async add() {
        const now = chosen();
        if (now === void 0 || busy) {
          return;
        }
        let staged = sources.staged.now();
        if (staged === void 0) {
          busy = true;
          update();
          try {
            staged = await sources.readStaged();
          } catch {
            staged = null;
          } finally {
            busy = false;
          }
          if (!open || chosen()?.provider.name !== now.provider.name) {
            update();
            return;
          }
        }
        const connected = isConnected(now.provider.name, sources.endpoints.now().rows, staged);
        const step = connectStep(now.provider, now.ticked, connected, null, sources.endpoints.now().supported);
        message = null;
        asking = false;
        if (step.kind === "refused") {
          message = step.message;
        } else if (step.kind === "ask-key") {
          entering = true;
          keyMessage = null;
        } else if (step.kind === "send") {
          await stage(step.id, step.body);
          return;
        }
        update();
      },
      async connect(key) {
        const now = chosen();
        if (now === void 0 || !entering) {
          return "clear";
        }
        if (busy) {
          return "keep";
        }
        const step = connectStep(now.provider, now.ticked, false, key, sources.endpoints.now().supported);
        if (step.kind !== "send") {
          keyMessage = step.kind === "refused" ? step.message : keyMessage;
          update();
          return "clear";
        }
        const outcome2 = await stage(step.id, step.body);
        return outcome2?.kind === "stale" ? "keep" : "clear";
      },
      cancel() {
        if (!busy) {
          entering = false;
          keyMessage = null;
          update();
        }
      },
      askRemove() {
        if (!busy) {
          settle();
          asking = true;
          update();
        }
      },
      cancelRemove() {
        asking = false;
        update();
      },
      async remove() {
        const id = selected;
        if (!asking || id === null) {
          return;
        }
        asking = false;
        const outcome2 = await alone(() => sources.remove(id));
        if (outcome2?.kind === "stale") {
          sources.notify(outcome2.message);
        } else if (outcome2?.kind === "refused") {
          sources.notify(outcome2.refusal.message);
        }
        update();
      },
      stop() {
        open = false;
        cleanup.run();
      }
    };
  }

  // src/screens/providers/draw-list.ts
  function rowElement3(row3, choose2) {
    const item2 = element("li", "rv-prov-row");
    item2.classList.toggle("rv-selected", row3.selected);
    const pick2 = element("button", "rv-prov-pick");
    pick2.type = "button";
    if (row3.selected) {
      pick2.setAttribute("aria-current", "true");
    }
    pick2.addEventListener("click", () => choose2(row3.name));
    const meta = element("span", "rv-prov-meta");
    meta.append(element("span", "rv-prov-name", row3.displayName));
    if (row3.noModels) {
      meta.append(element("span", "rv-prov-none", "No models yet"));
    }
    const stats = element("span", "rv-prov-stats");
    stats.append(
      element("span", `rv-prov-tier rv-tier-${row3.tier.replace(/[^a-z]/g, "")}`, row3.tierWord),
      element("span", "rv-prov-count", `${row3.count}${row3.stale ? " · stale" : ""}`)
    );
    pick2.append(markElement(row3.mark, "rv-prov-mark", LIST_SIZE), meta, stats);
    item2.append(pick2);
    return item2;
  }
  function drawList3(host, choose2) {
    const head2 = element("div", "rv-prov-head");
    head2.setAttribute("role", "status");
    const rows3 = element("ul", "rv-prov-rows");
    const note = element("p", "rv-prov-empty");
    host.append(head2, rows3, note);
    let drawn = "";
    return (view) => {
      if (head2.textContent !== view.head) {
        head2.textContent = view.head;
      }
      note.hidden = view.empty === null;
      note.textContent = view.empty ?? "";
      const text8 = JSON.stringify(view.rows);
      if (text8 !== drawn) {
        drawn = text8;
        rows3.replaceChildren(...view.rows.map((row3) => rowElement3(row3, choose2)));
      }
    };
  }

  // src/screens/providers/draw-key.ts
  var FOCUS = "data-rv-focus";
  function button12(className, words, act) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.setAttribute(FOCUS, className);
    made2.addEventListener("click", act);
    return made2;
  }
  function makeKeyBox(actions) {
    const box = element("div", "rv-prov-keyfield");
    const label = element("label", "rv-prov-kf-label");
    const input = element("input", "rv-prov-kf-input");
    input.type = "text";
    input.id = "rv-prov-key";
    input.autocomplete = "off";
    input.spellcheck = false;
    input.setAttribute("autocapitalize", "off");
    input.setAttribute("autocorrect", "off");
    input.setAttribute(FOCUS, "key");
    label.htmlFor = input.id;
    const message = element("span", "rv-prov-kf-err");
    message.setAttribute("role", "alert");
    const connect2 = async () => {
      let after = "clear";
      try {
        after = await actions.connect(input.value);
      } finally {
        if (after !== "keep") {
          input.value = "";
        }
      }
    };
    const connectButton = button12("rv-prov-connect", "Connect", () => void connect2().catch(() => void 0));
    const cancelButton = button12("rv-prov-kf-cancel", "Cancel", () => {
      input.value = "";
      actions.cancel();
    });
    input.addEventListener("keydown", (event) => {
      if (event.key === "Enter") {
        event.preventDefault();
        void connect2().catch(() => void 0);
      }
    });
    const buttons = element("div", "rv-prov-kf-actions");
    buttons.append(connectButton, cancelButton);
    const note = element("div", "rv-prov-kf-note");
    box.append(label, input, message, buttons, note);
    return {
      element: box,
      show(view, busy) {
        label.textContent = view.label;
        input.placeholder = view.placeholder;
        input.classList.toggle("rv-err", view.message !== null);
        message.textContent = view.message ?? "";
        message.hidden = view.message === null;
        note.textContent = view.note;
        connectButton.disabled = busy;
        cancelButton.disabled = busy;
      },
      clear() {
        input.value = "";
      },
      focus() {
        input.focus();
      }
    };
  }
  function questionElement(question4, busy, actions) {
    const box = element("div", "rv-prov-confirm");
    box.append(element("p", "rv-prov-question", question4));
    const buttons = element("div", "rv-prov-kf-actions");
    const remove = button12("rv-prov-confirm-remove", "Remove", () => actions.remove());
    const cancel = button12("rv-prov-kf-cancel", "Cancel", () => actions.cancelRemove());
    remove.disabled = busy;
    buttons.append(remove, cancel);
    box.append(buttons);
    return box;
  }

  // src/screens/providers/draw-panel.ts
  function select2(className, label, options, chosen) {
    const made2 = element("select", className);
    made2.setAttribute("aria-label", label);
    made2.setAttribute(FOCUS, className);
    for (const option of options) {
      const item2 = element("option", "", option.label);
      item2.value = option.value;
      made2.append(item2);
    }
    made2.value = chosen;
    return made2;
  }
  function modelElement(row3, actions) {
    const item2 = element("label", "rv-prov-mrow");
    item2.classList.toggle("rv-prov-variant", row3.snapshot);
    item2.classList.toggle("rv-prov-is-added", row3.added);
    if (row3.added) {
      item2.append(element("span", "rv-prov-added", "✓ Added"));
    } else {
      const box = element("input", "rv-prov-tick");
      box.type = "checkbox";
      box.checked = row3.ticked;
      box.setAttribute(FOCUS, `tick ${row3.id}`);
      box.addEventListener("change", () => actions.tick(row3.id, box.checked));
      item2.append(box);
    }
    const name = element("div", "rv-prov-mname");
    name.append(element("span", "rv-prov-mlabel", row3.label));
    if (row3.snapshots > 0) {
      const label = snapshotsLabel(row3.snapshots);
      const toggle2 = element("button", "rv-prov-snaps", row3.open ? label.replace(/^\+/, "−") : label);
      toggle2.type = "button";
      toggle2.setAttribute("aria-expanded", String(row3.open));
      toggle2.setAttribute(FOCUS, `snaps ${row3.id}`);
      toggle2.addEventListener("click", (event) => {
        event.preventDefault();
        actions.snapshots(row3.id);
      });
      name.append(toggle2);
    }
    const meta = element("div", "rv-prov-mmeta");
    meta.append(element("span", "rv-prov-mkind", row3.kind));
    if (row3.date !== null) {
      meta.append(element("span", "rv-prov-mdate", `· ${row3.date}`));
    }
    const main = element("div", "rv-prov-mmain");
    main.append(name, meta);
    const right = element("div", "rv-prov-mright");
    const at3 = row3.context.lastIndexOf(" ");
    if (at3 > 0) {
      const context = element("div", "rv-prov-mctx");
      context.append(element("b", "", row3.context.slice(0, at3)), row3.context.slice(at3));
      right.append(context);
    }
    if (row3.abilities.length > 0) {
      const chips = element("div", "rv-prov-mcaps");
      chips.append(...row3.abilities.map((ability) => element("span", "rv-prov-mcap", ability)));
      right.append(chips);
    }
    item2.append(main, right);
    return item2;
  }
  function panelElements(view, actions, key) {
    const head2 = element("div", "rv-prov-dhead");
    const main = element("div", "rv-prov-dmain");
    const sub = element("div", "rv-prov-dsub");
    sub.append(
      element("span", `rv-prov-tier rv-tier-${view.tier.replace(/[^a-z]/g, "")}`, view.tierWord),
      element("span", "rv-prov-dcount", view.count),
      element("span", "rv-prov-live", `· ${view.live}`)
    );
    main.append(element("h2", "rv-prov-dtitle", view.displayName), sub);
    head2.append(markElement(view.mark, "rv-prov-dlogo", PANEL_SIZE), main);
    const out = [head2];
    const acting = element("div", "rv-prov-acting");
    if (view.keyBox !== null) {
      key.show(view.keyBox, view.busy);
      acting.append(key.element);
    }
    if (view.message !== null) {
      acting.append(element("div", "rv-prov-message", view.message));
    }
    if (view.question !== null) {
      acting.append(questionElement(view.question, view.busy, actions));
    }
    if (acting.childElementCount > 0) {
      out.push(acting);
    }
    if (view.staleNote !== null) {
      out.push(element("div", "rv-prov-stale-note", view.staleNote));
    }
    if (view.rows === null || view.keyBox !== null) {
      return out;
    }
    const bar = element("div", "rv-prov-pickbar");
    const type = select2("rv-prov-type", "Type", view.kinds.map((one) => ({ value: one.kind, label: one.label })), view.kind ?? "");
    type.addEventListener("change", () => actions.kind(type.value));
    const family = select2(
      "rv-prov-family",
      "Family",
      [{ value: "", label: view.allFamilies }, ...view.families.map((one) => ({ value: one, label: one }))],
      view.family ?? ""
    );
    family.addEventListener("change", () => actions.family(family.value === "" ? null : family.value));
    const add = element("button", "rv-prov-add", view.add);
    add.type = "button";
    add.disabled = !view.canAdd;
    add.setAttribute(FOCUS, "add");
    add.addEventListener("click", () => actions.add());
    bar.append(type, family, add);
    if (view.keySet) {
      bar.append(element("span", "rv-prov-keyset", "✓ Key set"));
    }
    if (view.remove) {
      const remove = element("button", "rv-prov-remove", "Remove");
      remove.type = "button";
      remove.disabled = view.busy;
      remove.setAttribute(FOCUS, "remove");
      remove.addEventListener("click", () => actions.askRemove());
      bar.append(remove);
    }
    const models = element("div", "rv-prov-models");
    if (view.rows.length === 0) {
      models.append(element("div", "rv-prov-nomodels", "No models."));
    } else {
      models.append(...view.rows.map((row3) => modelElement(row3, actions)));
    }
    out.push(bar, models);
    return out;
  }
  function nothingChosen() {
    const box = element("div", "rv-prov-ph");
    box.append(element("b", "", NOTHING_CHOSEN.title), element("span", "", NOTHING_CHOSEN.text));
    return box;
  }
  function drawPanel(host, actions) {
    let drawn;
    const keyBox = makeKeyBox(actions);
    let entering = false;
    return (view) => {
      const text8 = JSON.stringify(view);
      if (text8 === drawn) {
        return;
      }
      drawn = text8;
      const focused3 = document.activeElement;
      const key = focused3 instanceof HTMLElement && host.contains(focused3) ? focused3.getAttribute(FOCUS) : null;
      const open = view !== null && view.keyBox !== null;
      const opening = open && !entering;
      entering = open;
      if (!entering) {
        keyBox.clear();
      }
      host.replaceChildren(...view === null ? [nothingChosen()] : panelElements(view, actions, keyBox));
      if (opening) {
        keyBox.focus();
      } else if (key !== null) {
        const again = Array.from(host.querySelectorAll(`[${FOCUS}]`)).find((one) => one.getAttribute(FOCUS) === key);
        again?.focus();
      }
    };
  }

  // src/screens/providers/draw.ts
  function refreshButton(className, act) {
    const button14 = element("button", className);
    button14.type = "button";
    button14.addEventListener("click", () => act()?.refresh());
    return button14;
  }
  function controls2(host, act) {
    const top = element("div", "rv-prov-top");
    const generated = element("span", "rv-prov-generated");
    const refresh = refreshButton("rv-prov-refresh", act);
    top.append(generated, refresh);
    const chips = element("div", "rv-prov-chips");
    chips.setAttribute("role", "group");
    chips.setAttribute("aria-label", "Kinds");
    host.append(top, chips);
    let drawn = "";
    return (view) => {
      generated.textContent = view.generated ?? "";
      refresh.textContent = view.refresh.label;
      refresh.disabled = !view.refresh.enabled;
      chips.hidden = view.chips.length === 0;
      const text8 = JSON.stringify(view.chips);
      if (text8 === drawn) {
        return;
      }
      drawn = text8;
      chips.replaceChildren(
        ...view.chips.map((chip3) => {
          const button14 = element("button", chip3.on ? "rv-prov-chip rv-on" : "rv-prov-chip", `${chip3.label} ${chip3.count}`);
          button14.type = "button";
          button14.setAttribute("aria-pressed", String(chip3.on));
          button14.addEventListener("click", () => act()?.bucket(chip3.kind));
          return button14;
        })
      );
    };
  }
  function sheetState(host, act) {
    const spinner = element("span", "rv-prov-spin");
    spinner.setAttribute("aria-hidden", "true");
    const words = element("b", "rv-prov-state-text");
    const again = refreshButton("rv-prov-refresh rv-prov-again", act);
    host.setAttribute("role", "status");
    host.append(spinner, words, again);
    return (view) => {
      host.hidden = view.note === null && view.message === null;
      spinner.hidden = view.note === null;
      words.textContent = view.note ?? view.message ?? "";
      again.hidden = view.message === null;
      again.textContent = view.refresh.label;
      again.disabled = !view.refresh.enabled;
    };
  }
  function draw14(host) {
    const top = element("div", "rv-prov-controls");
    const state2 = element("div", "rv-prov-state");
    const list2 = element("div", "rv-prov-list");
    list2.setAttribute("aria-label", "Providers");
    const details2 = element("div", "rv-prov-details");
    const split = element("div", "rv-prov-split");
    split.append(list2, details2);
    host.append(top, state2, split);
    let screen;
    const showControls = controls2(top, () => screen);
    const showState = sheetState(state2, () => screen);
    const showList = drawList3(list2, (name) => screen?.choose(name));
    const showPanel = drawPanel(details2, {
      kind: (kind2) => screen?.kind(kind2),
      family: (family) => screen?.family(family),
      tick: (id, on) => screen?.tick(id, on),
      snapshots: (id) => screen?.snapshots(id),
      add: () => void screen?.add(),
      connect: (key) => screen?.connect(key) ?? Promise.resolve("clear"),
      cancel: () => screen?.cancel(),
      askRemove: () => screen?.askRemove(),
      cancelRemove: () => screen?.cancelRemove(),
      remove: () => void screen?.remove()
    });
    const sources = {
      sheet,
      endpoints,
      staged: stagedConnections,
      readStaged: readStagedConnections,
      refresh: () => void sheet.refresh(),
      connect: (id, body) => endpoints.connect(id, body),
      remove: (id) => endpoints.remove(id),
      notify: (text8) => notify("error", text8)
    };
    screen = openProviders(sources, (view) => {
      showControls(view);
      showState(view);
      split.hidden = view.phase !== "ready";
      showList(view);
      showPanel(view.panel);
    });
    return () => screen?.stop();
  }

  // src/screens/providers/register.ts
  registerScreen({
    hash: "#/providers",
    title: "Add a model",
    back: "#/remote",
    modes: ["browser", "panel"],
    render: draw14
  });

  // src/services/online.ts
  var CONFIG7 = "/admin/config";
  var ENDPOINTS3 = "/admin/endpoints";
  var LIST_EVERY_MS3 = 5e3;
  function readModel2(value) {
    const name = filled(at(value, "name"));
    if (name === null) {
      return void 0;
    }
    const endpoints2 = list(at(value, "endpoints")).filter((id) => typeof id === "string" && id !== "");
    return {
      name,
      kind: filled(at(value, "kind")) ?? "chat",
      context: positive(at(value, "context")),
      images: at(value, "images") === true,
      upstream: text(at(value, "upstream"), ""),
      endpoint: endpoints2[0] ?? null,
      endpoints: [...new Set(endpoints2)]
    };
  }
  function readOnlineModels(value) {
    const config = objectOf(loose(value).config);
    if (config === void 0) {
      return void 0;
    }
    return list(config["model"]).map(readModel2).filter((model) => model !== void 0);
  }
  function withKeys(models, connections) {
    return models.map((model) => {
      const connection = connections.find((one) => one.id === model.endpoint);
      return { ...model, keyStatus: connection?.status ?? null, hint: connection?.hint ?? null };
    });
  }
  function endpointLabel(row3) {
    if (row3.endpoint === null) {
      return "";
    }
    return row3.keyStatus === "set" ? `${row3.endpoint} · key set` : row3.endpoint;
  }
  function onlineStore(deps) {
    let asked2 = 0;
    let used = 0;
    let keys = [];
    let models = [];
    const made2 = makeStore({ known: false, rows: [] }, () => deps.every(LIST_EVERY_MS3, () => ask(false)));
    async function ask(fresh) {
      asked2 += 1;
      const mine = asked2;
      const [config, connections] = await Promise.all([deps.askConfig(fresh), deps.askEndpoints(fresh)]);
      if (mine < used) {
        return;
      }
      used = mine;
      const read2 = readEndpoints(connections);
      if (read2 !== void 0) {
        keys = read2.rows.map((row3) => ({ id: row3.id, status: row3.status, hint: row3.hint }));
      }
      if (config !== void 0) {
        const found = readOnlineModels(config);
        if (found === void 0) {
          deps.unreadable();
          return;
        }
        models = found;
        made2.set({ known: true, rows: withKeys(models, keys) });
      } else if (made2.store.now().known) {
        made2.set({ known: true, rows: withKeys(models, keys) });
      }
    }
    return { ...made2.store, refresh: () => ask(true) };
  }
  var online = onlineStore({
    askConfig(fresh) {
      if (fresh) {
        forget(CONFIG7);
      }
      return get(CONFIG7);
    },
    askEndpoints(fresh) {
      if (fresh) {
        forget(ENDPOINTS3);
      }
      return get(ENDPOINTS3);
    },
    every: (intervalMs, task) => every(intervalMs, task, CONFIG7),
    unreadable: () => notify("error", unreadable(200))
  });

  // src/screens/remote/view.ts
  var NO_CONNECTIONS = "No connections yet.";
  var CUT_AT = 30;
  function keyChip(status2) {
    const label = status2 === "set" ? "Key set" : status2 === "reenter" ? "Enter again" : "No key";
    return { label, tone: status2 };
  }
  function contextTag(tokens) {
    const label = contextLabel(tokens);
    return label === "" ? null : label.replace(/ ctx$/, " context");
  }
  function headText2(connections, models) {
    const one = (count6, word2) => `${count6} ${word2}${count6 === 1 ? "" : "s"}`;
    return `${one(connections, "connection")} · ${one(models, "model")}`;
  }
  function markFor(endpoint, name) {
    return endpoint === null ? markOf("", name) : markOf(endpoint, endpoint);
  }
  function modelRow2({ row: row3, connection }, selected) {
    const cut2 = row3.name.length > CUT_AT;
    return {
      name: row3.name,
      text: cut2 ? `${row3.name.slice(0, CUT_AT)}…` : row3.name,
      whole: cut2 ? row3.name : null,
      sub: endpointLabel(row3),
      context: contextLabel(row3.context),
      mark: markFor(row3.endpoint, row3.name),
      connection,
      selected
    };
  }
  function modelPanel(row3) {
    const tags = [];
    const context = contextTag(row3.context);
    if (context !== null) {
      tags.push({ label: context, vision: false });
    }
    if (row3.images) {
      tags.push({ label: "Vision", vision: true });
    }
    tags.push({ label: kindWord(row3.kind), vision: false });
    return { kind: "model", name: row3.name, sub: endpointLabel(row3), mark: markFor(row3.endpoint, row3.name), tags, upstream: row3.upstream };
  }
  function connectionPanel(connection, effect, choices) {
    return {
      kind: "connection",
      id: connection.id,
      protocol: connection.protocol,
      baseUrl: connection.baseUrl,
      key: keyChip(connection.status),
      hint: connection.hint,
      mark: markFor(connection.id, connection.id),
      models: connection.models.map((model) => ({ name: model.name, upstream: model.upstream })),
      question: choices.asking === true ? removeQuestion(connection.id, connection.models.length) : null,
      busy: choices.busy === true,
      remove: canRemove(connection.id, effect.rows, choices.staged ?? null)
    };
  }
  function remoteView(online2, effect, choices) {
    const known = online2.known && effect.known;
    const counts = kindCounts(online2.rows.map((row3) => [row3.kind]));
    const chips = KINDS.map((chip3) => ({
      kind: chip3.kind,
      label: chip3.label,
      count: counts[chip3.kind ?? "all"] ?? 0,
      on: chip3.kind === choices.filter
    }));
    const shown3 = choices.filter === null ? online2.rows : online2.rows.filter((row3) => row3.kind === choices.filter);
    const connections = [...effect.rows].sort((a, b) => a.id < b.id ? -1 : a.id > b.id ? 1 : 0);
    const ids = new Set(connections.map((connection) => connection.id));
    const under = (connection) => shown3.filter((row3) => row3.endpoints.includes(connection.id)).map((row3) => ({ row: { ...row3, endpoint: connection.id, keyStatus: connection.status, hint: connection.hint }, connection: connection.id }));
    const others = shown3.filter((row3) => !row3.endpoints.some((id) => ids.has(id))).map((row3) => ({ row: row3, connection: null }));
    const drawn = [...connections.flatMap(under), ...others];
    const selection = choices.selection;
    const chosenConnection = selection?.kind === "connection" ? connections.find((one) => one.id === selection.id) : void 0;
    const chosenModel = chosenConnection !== void 0 ? void 0 : drawn.find((one) => selection?.kind === "model" && one.connection === selection.connection && one.row.name === selection.name) ?? drawn[0];
    const isChosen = (one) => one.connection === chosenModel?.connection && one.row.name === chosenModel.row.name;
    let panel = null;
    if (chosenConnection !== void 0) {
      panel = connectionPanel(chosenConnection, effect, choices);
    } else if (chosenModel !== void 0) {
      panel = modelPanel(chosenModel.row);
    }
    return {
      known,
      chips,
      head: known ? headText2(connections.length, new Set(drawn.map((one) => one.row.name)).size) : "",
      connections: connections.map((connection) => ({
        id: connection.id,
        protocol: connection.protocol,
        baseUrl: connection.baseUrl,
        key: keyChip(connection.status),
        mark: markFor(connection.id, connection.id),
        selected: connection === chosenConnection,
        models: under(connection).map((one) => modelRow2(one, isChosen(one)))
      })),
      others: others.map((one) => modelRow2(one, isChosen(one))),
      empty: known && connections.length === 0 ? NO_CONNECTIONS : null,
      panel
    };
  }

  // src/screens/remote/controller.ts
  function openRemote(sources, show2) {
    let open = true;
    let filter = null;
    let selection = null;
    let asking = false;
    let busy = false;
    const cleanup = makeCleanup();
    const update = () => {
      if (open) {
        show2(remoteView(sources.online.now(), sources.endpoints.now(), { filter, selection, asking, busy, staged: sources.staged.now() ?? null }));
      }
    };
    cleanup.watch(sources.online, update);
    cleanup.watch(sources.endpoints, update);
    cleanup.watch(sources.staged, update);
    const removable = (id) => {
      const panel = remoteView(sources.online.now(), sources.endpoints.now(), { filter, selection, staged: sources.staged.now() ?? null }).panel;
      return panel?.kind === "connection" && panel.id === id && panel.remove;
    };
    return {
      filter(kind2) {
        filter = kind2;
        update();
      },
      chooseModel(connection, name) {
        asking = false;
        selection = { kind: "model", connection, name };
        update();
      },
      chooseConnection(id) {
        asking = false;
        selection = { kind: "connection", id };
        update();
      },
      askRemove() {
        if (selection?.kind === "connection" && !busy && removable(selection.id)) {
          asking = true;
          update();
        }
      },
      cancelRemove() {
        asking = false;
        update();
      },
      async remove() {
        if (!asking || busy || selection?.kind !== "connection") {
          return;
        }
        const id = selection.id;
        asking = false;
        if (!removable(id)) {
          update();
          return;
        }
        busy = true;
        update();
        let outcome2;
        try {
          outcome2 = await sources.remove(id);
        } finally {
          busy = false;
        }
        if (outcome2.kind === "stale") {
          sources.notify(outcome2.message);
        } else if (outcome2.kind === "refused") {
          sources.notify(outcome2.refusal.message);
        }
        update();
      },
      stop() {
        open = false;
        cleanup.run();
      }
    };
  }

  // src/screens/remote/draw-list.ts
  function keyElement(key) {
    return element("span", `rv-remote-key rv-key-${key.tone}`, key.label);
  }
  function pick(item2, selected, choose2) {
    item2.classList.toggle("rv-selected", selected);
    const button14 = element("button", "rv-remote-pick");
    button14.type = "button";
    if (selected) {
      button14.setAttribute("aria-current", "true");
    }
    button14.addEventListener("click", choose2);
    item2.append(button14);
    return button14;
  }
  function modelElement2(row3, under, actions) {
    const item2 = element("li", under ? "rv-remote-model rv-remote-under" : "rv-remote-model");
    const button14 = pick(item2, row3.selected, () => actions.chooseModel(row3.connection, row3.name));
    const meta = element("span", "rv-remote-meta");
    const name = element("span", "rv-remote-name", row3.text);
    if (row3.whole !== null) {
      name.title = row3.whole;
    }
    meta.append(name, element("span", "rv-remote-sub", row3.sub));
    button14.append(markElement(row3.mark, "rv-prov-mark", LIST_SIZE), meta, element("span", "rv-remote-ctx", row3.context));
    return item2;
  }
  function connectionElement(row3, actions) {
    const item2 = element("li", "rv-remote-conn");
    const button14 = pick(item2, row3.selected, () => actions.chooseConnection(row3.id));
    const meta = element("span", "rv-remote-meta");
    const name = element("span", "rv-remote-cname");
    name.append(element("span", "rv-remote-conn-id", row3.id), element("span", "rv-remote-proto", row3.protocol));
    meta.append(name, element("span", "rv-remote-url", row3.baseUrl));
    button14.append(markElement(row3.mark, "rv-prov-mark", LIST_SIZE), meta, keyElement(row3.key));
    return item2;
  }
  function drawList4(host, actions) {
    const head2 = element("div", "rv-remote-head");
    head2.setAttribute("role", "status");
    const rows3 = element("ul", "rv-remote-rows");
    const empty = element("p", "rv-remote-empty");
    host.append(head2, rows3, empty);
    let drawn = "";
    return (view) => {
      if (head2.textContent !== view.head) {
        head2.textContent = view.head;
      }
      empty.hidden = view.empty === null;
      empty.textContent = view.empty ?? "";
      const text8 = JSON.stringify([view.connections, view.others]);
      if (text8 === drawn) {
        return;
      }
      drawn = text8;
      rows3.replaceChildren(
        ...view.connections.flatMap((connection) => [
          connectionElement(connection, actions),
          ...connection.models.map((model) => modelElement2(model, true, actions))
        ]),
        ...view.others.map((model) => modelElement2(model, false, actions))
      );
    };
  }

  // src/screens/remote/draw-panel.ts
  function button13(className, words, act) {
    const made2 = element("button", className, words);
    made2.type = "button";
    made2.addEventListener("click", act);
    return made2;
  }
  function head(view, title, sub) {
    const box = element("div", "rv-remote-dhead");
    const main = element("div", "rv-remote-dmain");
    main.append(title, sub);
    box.append(markElement(view.mark, "rv-prov-dlogo", PANEL_SIZE), main);
    return box;
  }
  function modelPanel2(view) {
    const tags = element("div", "rv-remote-tags");
    tags.append(...view.tags.map((tag) => element("span", tag.vision ? "rv-remote-tag rv-vision" : "rv-remote-tag", tag.label)));
    const specs = element("div", "rv-remote-specs");
    specs.append(element("span", "rv-remote-api", "API"));
    const upstream = element("div", "rv-remote-upbox");
    upstream.append(element("span", "rv-remote-upstream", view.upstream));
    return [head(view, element("h2", "rv-remote-dtitle", view.name), element("div", "rv-remote-dsub", view.sub)), tags, specs, upstream];
  }
  function connectionPanel2(view, actions) {
    const title = element("h2", "rv-remote-dtitle rv-remote-mono", view.id);
    const name = element("div", "rv-remote-dname");
    name.append(title, element("span", "rv-remote-proto", view.protocol));
    const key = element("div", "rv-remote-tags");
    key.append(keyElement(view.key));
    if (view.hint !== null) {
      key.append(element("span", "rv-remote-hint", view.hint));
    }
    const models = element("div", "rv-remote-epmodels");
    if (view.models.length === 0) {
      models.append(element("span", "rv-remote-nomodels", "No models."));
    } else {
      models.append(
        ...view.models.map((model) => {
          const line3 = element("div", "rv-remote-epmodel");
          line3.append(element("span", "rv-remote-mono", model.name), element("span", "rv-remote-epup", `← ${model.upstream}`));
          return line3;
        })
      );
    }
    const acting = element("div", "rv-remote-acting");
    if (view.remove) {
      const remove = button13("rv-remote-remove", "Remove", () => actions.askRemove());
      remove.disabled = view.busy;
      acting.append(remove);
    }
    if (view.remove && view.question !== null) {
      const confirm = element("div", "rv-remote-confirm");
      const buttons = element("div", "rv-remote-confirm-actions");
      buttons.append(button13("rv-remote-confirm-remove", "Remove", () => actions.remove()), button13("rv-remote-cancel", "Cancel", () => actions.cancelRemove()));
      confirm.append(element("p", "rv-remote-question", view.question), buttons);
      acting.append(confirm);
    }
    const shown3 = acting.childElementCount > 0 ? [acting] : [];
    return [head(view, name, element("div", "rv-remote-durl", view.baseUrl)), key, ...shown3, models];
  }
  function drawPanel2(host, actions) {
    let drawn;
    return (view) => {
      const text8 = JSON.stringify(view);
      if (text8 === drawn) {
        return;
      }
      drawn = text8;
      if (view === null) {
        host.replaceChildren();
      } else {
        host.replaceChildren(...view.kind === "model" ? modelPanel2(view) : connectionPanel2(view, actions));
      }
    };
  }

  // src/screens/remote/draw.ts
  function controls3(host, act) {
    const top = element("div", "rv-remote-top");
    const add = element("a", "rv-remote-add", "＋ Add a model");
    add.href = "#/providers";
    top.append(add);
    const chips = element("div", "rv-remote-chips");
    chips.setAttribute("role", "group");
    chips.setAttribute("aria-label", "Kinds");
    host.append(top, chips);
    let drawn = "";
    return (view) => {
      const text8 = JSON.stringify(view.chips);
      if (text8 === drawn) {
        return;
      }
      drawn = text8;
      chips.replaceChildren(
        ...view.chips.map((chip3) => {
          const button14 = element("button", chip3.on ? "rv-remote-chip rv-on" : "rv-remote-chip", `${chip3.label} ${chip3.count}`);
          button14.type = "button";
          button14.setAttribute("aria-pressed", String(chip3.on));
          button14.addEventListener("click", () => act()?.filter(chip3.kind));
          return button14;
        })
      );
    };
  }
  function draw15(host) {
    const top = element("div", "rv-remote-controls");
    const list2 = element("div", "rv-remote-list");
    list2.setAttribute("aria-label", "Connections and their models");
    const details2 = element("div", "rv-remote-details");
    const split = element("div", "rv-remote-split");
    split.append(list2, details2);
    host.append(top, split);
    let screen;
    const showControls = controls3(top, () => screen);
    const showList = drawList4(list2, {
      chooseModel: (connection, name) => screen?.chooseModel(connection, name),
      chooseConnection: (id) => screen?.chooseConnection(id)
    });
    const showPanel = drawPanel2(details2, {
      askRemove: () => screen?.askRemove(),
      cancelRemove: () => screen?.cancelRemove(),
      remove: () => void screen?.remove()
    });
    const sources = {
      online,
      endpoints,
      staged: stagedConnections,
      remove: (id) => endpoints.remove(id),
      notify: (text8) => notify("error", text8)
    };
    screen = openRemote(sources, (view) => {
      showControls(view);
      showList(view);
      showPanel(view.panel);
    });
    return () => screen?.stop();
  }

  // src/screens/remote/register.ts
  registerScreen({
    hash: "#/remote",
    title: "Remote",
    menu: { label: "Remote", icon: "☁", order: 20 },
    modes: ["browser", "panel"],
    render: draw15
  });

  // src/screens/settings/draw.ts
  function address(key) {
    return `#/settings/${key}`;
  }
  function draw16(host, context, shown3) {
    const sections = sectionsFor(context.mode);
    const chosen = sections.find((section) => address(section.key) === shown3) ?? sections[0];
    const nav = element("nav", "rv-settings-nav");
    nav.setAttribute("aria-label", "Settings sections");
    for (const section of sections) {
      const item2 = element("a", "rv-set-item", section.label);
      item2.href = address(section.key);
      if (section === chosen) {
        item2.classList.add("rv-active");
        item2.setAttribute("aria-current", "page");
      }
      nav.append(item2);
    }
    const content = element("div", "rv-settings-content");
    const body = element("div", "rv-settings-body");
    body.append(nav, content);
    host.append(body);
    const cleanup = makeCleanup();
    cleanup.watch(stopped, (now) => {
      nav.hidden = now;
    });
    const left = chosen?.mount(content, context);
    return () => {
      cleanup.run();
      if (typeof left === "function") {
        left();
      }
    };
  }

  // src/screens/settings/register.ts
  registerScreen({
    hash: "#/settings",
    title: "Settings",
    menu: { label: "Settings", icon: "⚙", order: 60 },
    modes: ["browser", "panel"],
    subpages: (mode2) => sectionsFor(mode2).map((section) => section.key),
    render: draw16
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
      const status2 = message["status"];
      const body = message["body"];
      const contentType = message["contentType"];
      done({
        status: typeof status2 === "number" && Number.isInteger(status2) ? status2 : 0,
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
    return parts2.length === 4 && parts2[0] === "127" && parts2.every((part2) => /^(0|[1-9][0-9]{0,2})$/.test(part2) && Number(part2) <= 255);
  }
  function loopbackOrigin(text8) {
    const afterScheme = text8.replace(/^[a-z][a-z0-9+.-]*:\/\//i, "");
    if (afterScheme === text8 || /[/?#@\\]/.test(afterScheme)) {
      return null;
    }
    let url;
    try {
      url = new URL(text8);
    } catch {
      return null;
    }
    const good = (url.protocol === "http:" || url.protocol === "https:") && loopbackHost(url.hostname);
    return good ? url.origin : null;
  }
  function opened2(search2) {
    const query = new URLSearchParams(search2);
    if (query.get("mode") !== "panel") {
      return { mode: "browser", bridge: null };
    }
    const bridge = query.get("bridge");
    return { mode: "panel", bridge: bridge === null ? null : loopbackOrigin(bridge) };
  }

  // src/core/index.ts
  var WAITING2 = "Waiting for Workshop: the Gateway's data isn't available here.";
  function start() {
    const how = opened2(window.location.search);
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
      setWaiting(WAITING2);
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
/*
Libraries bundled into app.js, with their licenses.

========================================================================
dompurify 3.4.18 ((MPL-2.0 OR Apache-2.0))
========================================================================


                                 Apache License
                           Version 2.0, January 2004
                        http://www.apache.org/licenses/

   TERMS AND CONDITIONS FOR USE, REPRODUCTION, AND DISTRIBUTION

   1. Definitions.

      "License" shall mean the terms and conditions for use, reproduction,
      and distribution as defined by Sections 1 through 9 of this document.

      "Licensor" shall mean the copyright owner or entity authorized by
      the copyright owner that is granting the License.

      "Legal Entity" shall mean the union of the acting entity and all
      other entities that control, are controlled by, or are under common
      control with that entity. For the purposes of this definition,
      "control" means (i) the power, direct or indirect, to cause the
      direction or management of such entity, whether by contract or
      otherwise, or (ii) ownership of fifty percent (50%) or more of the
      outstanding shares, or (iii) beneficial ownership of such entity.

      "You" (or "Your") shall mean an individual or Legal Entity
      exercising permissions granted by this License.

      "Source" form shall mean the preferred form for making modifications,
      including but not limited to software source code, documentation
      source, and configuration files.

      "Object" form shall mean any form resulting from mechanical
      transformation or translation of a Source form, including but
      not limited to compiled object code, generated documentation,
      and conversions to other media types.

      "Work" shall mean the work of authorship, whether in Source or
      Object form, made available under the License, as indicated by a
      copyright notice that is included in or attached to the work
      (an example is provided in the Appendix below).

      "Derivative Works" shall mean any work, whether in Source or Object
      form, that is based on (or derived from) the Work and for which the
      editorial revisions, annotations, elaborations, or other modifications
      represent, as a whole, an original work of authorship. For the purposes
      of this License, Derivative Works shall not include works that remain
      separable from, or merely link (or bind by name) to the interfaces of,
      the Work and Derivative Works thereof.

      "Contribution" shall mean any work of authorship, including
      the original version of the Work and any modifications or additions
      to that Work or Derivative Works thereof, that is intentionally
      submitted to Licensor for inclusion in the Work by the copyright owner
      or by an individual or Legal Entity authorized to submit on behalf of
      the copyright owner. For the purposes of this definition, "submitted"
      means any form of electronic, verbal, or written communication sent
      to the Licensor or its representatives, including but not limited to
      communication on electronic mailing lists, source code control systems,
      and issue tracking systems that are managed by, or on behalf of, the
      Licensor for the purpose of discussing and improving the Work, but
      excluding communication that is conspicuously marked or otherwise
      designated in writing by the copyright owner as "Not a Contribution."

      "Contributor" shall mean Licensor and any individual or Legal Entity
      on behalf of whom a Contribution has been received by Licensor and
      subsequently incorporated within the Work.

   2. Grant of Copyright License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      copyright license to reproduce, prepare Derivative Works of,
      publicly display, publicly perform, sublicense, and distribute the
      Work and such Derivative Works in Source or Object form.

   3. Grant of Patent License. Subject to the terms and conditions of
      this License, each Contributor hereby grants to You a perpetual,
      worldwide, non-exclusive, no-charge, royalty-free, irrevocable
      (except as stated in this section) patent license to make, have made,
      use, offer to sell, sell, import, and otherwise transfer the Work,
      where such license applies only to those patent claims licensable
      by such Contributor that are necessarily infringed by their
      Contribution(s) alone or by combination of their Contribution(s)
      with the Work to which such Contribution(s) was submitted. If You
      institute patent litigation against any entity (including a
      cross-claim or counterclaim in a lawsuit) alleging that the Work
      or a Contribution incorporated within the Work constitutes direct
      or contributory patent infringement, then any patent licenses
      granted to You under this License for that Work shall terminate
      as of the date such litigation is filed.

   4. Redistribution. You may reproduce and distribute copies of the
      Work or Derivative Works thereof in any medium, with or without
      modifications, and in Source or Object form, provided that You
      meet the following conditions:

      (a) You must give any other recipients of the Work or
          Derivative Works a copy of this License; and

      (b) You must cause any modified files to carry prominent notices
          stating that You changed the files; and

      (c) You must retain, in the Source form of any Derivative Works
          that You distribute, all copyright, patent, trademark, and
          attribution notices from the Source form of the Work,
          excluding those notices that do not pertain to any part of
          the Derivative Works; and

      (d) If the Work includes a "NOTICE" text file as part of its
          distribution, then any Derivative Works that You distribute must
          include a readable copy of the attribution notices contained
          within such NOTICE file, excluding those notices that do not
          pertain to any part of the Derivative Works, in at least one
          of the following places: within a NOTICE text file distributed
          as part of the Derivative Works; within the Source form or
          documentation, if provided along with the Derivative Works; or,
          within a display generated by the Derivative Works, if and
          wherever such third-party notices normally appear. The contents
          of the NOTICE file are for informational purposes only and
          do not modify the License. You may add Your own attribution
          notices within Derivative Works that You distribute, alongside
          or as an addendum to the NOTICE text from the Work, provided
          that such additional attribution notices cannot be construed
          as modifying the License.

      You may add Your own copyright statement to Your modifications and
      may provide additional or different license terms and conditions
      for use, reproduction, or distribution of Your modifications, or
      for any such Derivative Works as a whole, provided Your use,
      reproduction, and distribution of the Work otherwise complies with
      the conditions stated in this License.

   5. Submission of Contributions. Unless You explicitly state otherwise,
      any Contribution intentionally submitted for inclusion in the Work
      by You to the Licensor shall be under the terms and conditions of
      this License, without any additional terms or conditions.
      Notwithstanding the above, nothing herein shall supersede or modify
      the terms of any separate license agreement you may have executed
      with Licensor regarding such Contributions.

   6. Trademarks. This License does not grant permission to use the trade
      names, trademarks, service marks, or product names of the Licensor,
      except as required for reasonable and customary use in describing the
      origin of the Work and reproducing the content of the NOTICE file.

   7. Disclaimer of Warranty. Unless required by applicable law or
      agreed to in writing, Licensor provides the Work (and each
      Contributor provides its Contributions) on an "AS IS" BASIS,
      WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or
      implied, including, without limitation, any warranties or conditions
      of TITLE, NON-INFRINGEMENT, MERCHANTABILITY, or FITNESS FOR A
      PARTICULAR PURPOSE. You are solely responsible for determining the
      appropriateness of using or redistributing the Work and assume any
      risks associated with Your exercise of permissions under this License.

   8. Limitation of Liability. In no event and under no legal theory,
      whether in tort (including negligence), contract, or otherwise,
      unless required by applicable law (such as deliberate and grossly
      negligent acts) or agreed to in writing, shall any Contributor be
      liable to You for damages, including any direct, indirect, special,
      incidental, or consequential damages of any character arising as a
      result of this License or out of the use or inability to use the
      Work (including but not limited to damages for loss of goodwill,
      work stoppage, computer failure or malfunction, or any and all
      other commercial damages or losses), even if such Contributor
      has been advised of the possibility of such damages.

   9. Accepting Warranty or Additional Liability. While redistributing
      the Work or Derivative Works thereof, You may choose to offer,
      and charge a fee for, acceptance of support, warranty, indemnity,
      or other liability obligations and/or rights consistent with this
      License. However, in accepting such obligations, You may act only
      on Your own behalf and on Your sole responsibility, not on behalf
      of any other Contributor, and only if You agree to indemnify,
      defend, and hold each Contributor harmless for any liability
      incurred by, or claims asserted against, such Contributor by reason
      of your accepting any such warranty or additional liability.

   END OF TERMS AND CONDITIONS

   APPENDIX: How to apply the Apache License to your work.

      To apply the Apache License to your work, attach the following
      boilerplate notice, with the fields enclosed by brackets "[]"
      replaced with your own identifying information. (Don't include
      the brackets!)  The text should be enclosed in the appropriate
      comment syntax for the file format. We also recommend that a
      file or class name and description of purpose be included on the
      same "printed page" as the copyright notice for easier
      identification within third-party archives.

   Copyright [yyyy] [name of copyright owner]

   Licensed under the Apache License, Version 2.0 (the "License");
   you may not use this file except in compliance with the License.
   You may obtain a copy of the License at

       http://www.apache.org/licenses/LICENSE-2.0

   Unless required by applicable law or agreed to in writing, software
   distributed under the License is distributed on an "AS IS" BASIS,
   WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
   See the License for the specific language governing permissions and
   limitations under the License.

========================================================================
marked 18.2.1 (MIT)
========================================================================

# License information

## Contribution License Agreement

If you contribute code to this project, you are implicitly allowing your code
to be distributed under the MIT license. You are also implicitly verifying that
all code is your original work. `</legalese>`

## Marked

Copyright (c) 2018+, MarkedJS (https://github.com/markedjs/)
Copyright (c) 2011-2018, Christopher Jeffrey (https://github.com/chjj/)

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.

## Markdown

Copyright © 2004, John Gruber
http://daringfireball.net/
All rights reserved.

Redistribution and use in source and binary forms, with or without modification, are permitted provided that the following conditions are met:

* Redistributions of source code must retain the above copyright notice, this list of conditions and the following disclaimer.
* Redistributions in binary form must reproduce the above copyright notice, this list of conditions and the following disclaimer in the documentation and/or other materials provided with the distribution.
* Neither the name “Markdown” nor the names of its contributors may be used to endorse or promote products derived from this software without specific prior written permission.

This software is provided by the copyright holders and contributors “as is” and any express or implied warranties, including, but not limited to, the implied warranties of merchantability and fitness for a particular purpose are disclaimed. In no event shall the copyright owner or contributors be liable for any direct, indirect, incidental, special, exemplary, or consequential damages (including, but not limited to, procurement of substitute goods or services; loss of use, data, or profits; or business interruption) however caused and on any theory of liability, whether in contract, strict liability, or tort (including negligence or otherwise) arising in any way out of the use of this software, even if advised of the possibility of such damage.
*/
