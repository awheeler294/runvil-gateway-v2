// The demo's pretend Gateway (milestone 17.9): the answers that change
// when the page clicks something (load and unload, staging and applying
// settings, profiles, downloads, the request monitor, Try it's chats),
// kept in memory only. Anything not answered here falls back to the
// example the API description gives for that route (fake.ts).

import {
  DEMO_KEY_HINT,
  HOME,
  type Json,
  LOG_LINES,
  DEMO_NEW_KEY,
  SAMPLE_SECRETS,
  nowSeconds,
  requestEntry,
  sampleConfig,
  sampleLibrary,
  sampleLogSources,
  sampleNamedKeys,
  sampleRequests,
} from "./data.ts";

/** An answer: status, JSON (or text with its type). */
export interface Reply {
  readonly status: number;
  readonly body: unknown;
  /** Content type when the body is not JSON. */
  readonly type?: string;
  /** Wait this long before answering, in milliseconds. */
  readonly delay?: number;
}

/** A request, as the page sent it. */
export interface Asked {
  readonly method: string;
  readonly path: string;
  readonly query: URLSearchParams;
  readonly body: unknown;
}

const ok = (body: unknown, delay?: number): Reply => (delay === undefined ? { status: 200, body } : { status: 200, body, delay });

const copy = <T>(value: T): T => JSON.parse(JSON.stringify(value)) as T;

let live: Json = sampleConfig();
let staged: Json | null = null;
let revision = 1;
let running = "default";
let saved = "default";
const library = sampleLibrary();
const loading = new Map<string, number>();
let requests: Json[] = sampleRequests();
let nextRequest = 5;
let namedKeys: Json[] = sampleNamedKeys();
let nextKey = 1;
interface Job {
  id: number;
  source: string;
  started: number;
}
const downloads: Job[] = [];
let nextDownload = 1;

const rev = (): string => `demo-revision-${revision}`;
const current = (): Json => staged ?? live;
const toStage = (): Json => {
  staged ??= copy(live);
  return staged;
};
const list = (value: unknown): Json[] => (Array.isArray(value) ? (value as Json[]) : []);
const stagedFiles = (): string[] => [`${HOME}\\.runvil\\gateway.toml.next`];
/** Keys staged from Secrets (milestone 18.9), by setting: only "(new key)" or "(removed)" is kept. */
const stagedKeys = new Map<string, string>();

/** Stages `what` for the key at `setting`; the answer. */
function stageKey(setting: string, what: string): Reply {
  toStage();
  stagedKeys.set(setting, what);
  revision += 1;
  return ok({ staged: stagedFiles(), revision: rev() });
}

/** The settings that differ between what runs and what is staged, as review rows. */
function changes(): Json[] {
  if (staged === null) {
    return [];
  }
  const rows: Json[] = [];
  for (const key of new Set([...Object.keys(live), ...Object.keys(staged)])) {
    const before = JSON.stringify(live[key] ?? null);
    const after = JSON.stringify(staged[key] ?? null);
    if (before !== after) {
      rows.push({
        path: key,
        running: live[key] ?? null,
        pending: staged[key] ?? null,
        applies: "apply",
        staged_by: { kind: "page", name: null, via: "admin_api" },
        restart_required: false,
        needs_secret: false,
      });
    }
  }
  for (const [path, pending] of stagedKeys) {
    rows.push({ path, running: "(unchanged)", pending, applies: "apply", secret: true, staged_by: { kind: "page", name: null, via: "admin_api" }, restart_required: false, needs_secret: false });
  }
  return rows;
}

/** `GET /admin/config`'s `settings`: the web search key (18.9), the allowed websites and the public address (18.10, locked: off). */
function settingsEntries(): Json {
  const server = (live["server"] ?? {}) as Json;
  return {
    "tools.web_search.api_key": SAMPLE_SECRETS.webSearchKey,
    "server.cors_origins": { value: server["cors_origins"] ?? [] },
    "server.public_tunnel": { value: false, state: "off" },
  };
}

/** Makes a named key in memory; the key shown once is plainly fake. */
function createKey(body: unknown): Reply {
  const asked = (body ?? {}) as Json;
  const row = {
    id: `demo00000000new${nextKey}`,
    name: typeof asked["name"] === "string" ? asked["name"] : "New key",
    hint: "rvg…-KEY",
    scope: asked["scope"] === "read" || asked["scope"] === "stage" ? asked["scope"] : "admin",
    created_at: new Date().toISOString().replace(/\.\d{3}Z$/, "Z"),
    expires_at: typeof asked["expires_at"] === "string" ? asked["expires_at"] : null,
    expired: false,
    last_used_at: null,
  };
  nextKey += 1;
  namedKeys = [...namedKeys, row];
  return { status: 201, body: { ...row, key: DEMO_NEW_KEY } };
}

function library_(): Json {
  return {
    models: library.map((model) => {
      const isLoading = loading.has(model.name);
      return {
        ...model,
        downloaded: true,
        state: isLoading ? "loading" : model.loaded ? "ready" : "unloaded",
        error: null,
        reload_required: false,
        memory_warning: null,
      };
    }),
  };
}

function aliasOf(model: string): string {
  const found = list(live["local_model"]).find((entry) => entry["source"] === model);
  return typeof found?.["name"] === "string" ? found["name"] : model;
}

function endpoints(): Json {
  return {
    revision: rev(),
    supported: { anthropic: "anthropic", deepseek: "openai", gemini: "openai", groq: "openai", mistral: "openai", openai: "openai", openrouter: "openai", xai: "openai" },
    endpoints: list(current()["endpoint"]).map((endpoint) => ({
      id: endpoint["id"],
      protocol: endpoint["protocol"],
      base_url: endpoint["base_url"],
      status: "set",
      hint: DEMO_KEY_HINT,
      models: list(current()["model"])
        .filter((model) => list(model["endpoints"]).includes(endpoint["id"] as Json))
        .map((model) => ({ name: model["name"], upstream: model["upstream"] })),
    })),
  };
}

function downloadList(): Json {
  const now = Date.now();
  const rows: Json[] = [];
  for (const job of [...downloads]) {
    const total = 2_497_281_024;
    const fraction = Math.min(1, (now - job.started) / 8000);
    if (fraction >= 1) {
      downloads.splice(downloads.indexOf(job), 1);
      if (!library.some((model) => model.name === job.source)) {
        const [repo = job.source, quant = "Q4_K_M"] = job.source.split(":");
        const [author = "demo", title = repo] = repo.split("/");
        library.push({ name: job.source, title, author, quant, repo: job.source, size_bytes: total, location: "gateway", removable: true, files: [`${title}.gguf`], added_by: "download", loaded: false });
      }
      continue;
    }
    rows.push({
      id: job.id,
      source: job.source,
      status: "running",
      error: null,
      bytes_done: Math.round(total * fraction),
      bytes_total: total,
      fraction,
      bytes_per_second: 312_000_000,
      eta_seconds: Math.round((1 - fraction) * 8),
      model: job.source,
      started_by: "download",
    });
  }
  return { downloads: rows };
}

function logs(query: URLSearchParams): Json {
  const sources = sampleLogSources();
  const id = query.get("source") ?? (sources["default_source_id"] as string);
  const source = list(sources["sources"]).find((entry) => entry["id"] === id);
  const lines = LOG_LINES[id] ?? [];
  const first = query.get("cursor") === null;
  return {
    status: "ok",
    reason: null,
    source_id: id,
    path: source?.["path"] ?? null,
    lines: first ? lines : [],
    cursor: `demo-cursor-${id}`,
    reset: first,
    reset_reason: first ? "initial" : null,
    dropped_bytes: 0,
    truncated_head: false,
    more_pending: false,
    size_bytes: 2954,
  };
}

function chat(body: unknown): Reply {
  const asked = body as Json | null;
  const model = typeof asked?.["model"] === "string" ? asked["model"] : "qwen8";
  const messages = list(asked?.["messages"]);
  const last = messages.at(-1)?.["content"];
  const prompt = typeof last === "string" ? last : "Hello";
  const content = `(Demo answer, made up) You asked: "${prompt.slice(0, 120)}". A real Gateway would pass this to ${model}.`;
  requests = [requestEntry(nextRequest, model, prompt, content, 0), ...requests];
  nextRequest += 1;
  return ok(
    {
      id: `chatcmpl-demo-${nextRequest}`,
      object: "chat.completion",
      created: Math.round(nowSeconds()),
      model,
      choices: [{ index: 0, message: { role: "assistant", content }, finish_reason: "stop" }],
      usage: { prompt_tokens: 12, completion_tokens: 24, total_tokens: 36 },
    },
    700,
  );
}

function load(model: string): Reply {
  const found = library.find((entry) => entry.name === model);
  if (found === undefined) {
    return { status: 404, body: { error: { message: `The demo has no model ${model}.`, type: "invalid_request_error", code: "model_not_found" } } };
  }
  loading.set(model, Date.now());
  return {
    status: 200,
    delay: 1600,
    body: { status: "loaded", model, evicted: [], context: 32768, max_context: null, memory_warning: null, cpu_fallback: null },
  };
}

function finishLoads(): void {
  for (const [model, started] of loading) {
    if (Date.now() - started >= 1500) {
      loading.delete(model);
      const found = library.find((entry) => entry.name === model);
      if (found !== undefined) {
        found.loaded = true;
      }
    }
  }
}

const modelOf = (body: unknown): string => {
  const value = (body as Json | null)?.["model"];
  return typeof value === "string" ? value : "";
};

/** The demo's own answer to `asked`, or `undefined` to use the description's example. */
export function answer(asked: Asked): Reply | undefined {
  finishLoads();
  const { method, path, query, body } = asked;
  const call = `${method} ${path}`;
  switch (call) {
    case "GET /admin/config":
      return ok({ config: copy(live), settings: settingsEntries(), revision: rev() });
    case "GET /admin/hf/token":
      return ok({ ...SAMPLE_SECRETS.hfToken, revision: rev() });
    case "PUT /admin/hf/token":
      return stageKey("hf.token", "(new key)");
    case "DELETE /admin/hf/token":
      return stageKey("hf.token", "(removed)");
    case "GET /admin/env":
      return ok(SAMPLE_SECRETS.env);
    case "PUT /admin/config":
      if (body !== null && typeof body === "object") {
        // The body is `{"config": <the document>}` (S-2.7).
        const sent = (body as Json)["config"];
        staged = copy(sent !== null && typeof sent === "object" ? (sent as Json) : (body as Json));
        revision += 1;
      }
      return ok({ staged: stagedFiles(), revision: rev() });
    case "GET /admin/config-dirty":
      return ok({ dirty: staged !== null, files: staged === null ? [] : stagedFiles(), sections: changes().map((row) => row["path"]), revision: rev() });
    case "GET /admin/config-pending":
      return ok({
        pending: staged !== null,
        config: copy(current()),
        changes: changes(),
        restart_required: false,
        profile: { active_profile: saved },
        file_changed_since_staged: false,
        revision: rev(),
      });
    case "POST /admin/config-apply":
      if (staged !== null) {
        live = staged;
        staged = null;
      }
      stagedKeys.clear();
      revision += 1;
      return ok({ applied: true, reloaded: true, restart_required: false, revision: rev() });
    case "POST /admin/config-revert":
      staged = null;
      stagedKeys.clear();
      revision += 1;
      return ok({ reverted: stagedFiles(), revision: rev() });
    case "GET /admin/api-keys":
      return ok({ keys: namedKeys });
    case "POST /admin/api-keys":
      return createKey(body);
    case "GET /admin/profiles":
      return ok({ profiles: list(live["profile"]).map((entry) => entry["name"]) });
    case "POST /admin/switch-profile": {
      const name = (body as Json | null)?.["name"];
      saved = typeof name === "string" ? name : saved;
      return ok({ profile: saved, restart_required: saved !== running });
    }
    case "GET /admin/status":
      return ok({
        profile: running,
        progress: { busy: loading.size > 0, text: loading.size > 0 ? "Loading a model" : "" },
        models: library.filter((model) => model.loaded).map((model) => aliasOf(model.name)),
        loading_models: [...loading.keys()].map(aliasOf),
      });
    case "GET /admin/library":
      return ok(library_());
    case "POST /admin/load-model":
      return load(modelOf(body));
    case "POST /admin/unload-model": {
      const model = modelOf(body);
      const found = library.find((entry) => entry.name === model);
      const was = found?.loaded === true;
      loading.delete(model);
      if (found !== undefined) {
        found.loaded = false;
      }
      return ok({ status: "unloaded", model, was_loaded: was }, 300);
    }
    case "POST /admin/library/remove": {
      const model = modelOf(body);
      const at = library.findIndex((entry) => entry.name === model);
      const freed = at === -1 ? 0 : (library[at]?.size_bytes ?? 0);
      if (at !== -1) {
        library.splice(at, 1);
      }
      return ok({ removed: model, freed_bytes: freed }, 300);
    }
    case "GET /admin/load-progress": {
      const model = query.get("model") ?? "";
      const started = loading.get(model);
      const total = library.find((entry) => entry.name === model)?.size_bytes ?? 1;
      const fraction = started === undefined ? 1 : Math.min(0.99, (Date.now() - started) / 1500);
      const phase = started === undefined ? (library.find((entry) => entry.name === model)?.loaded === true ? "ready" : "unloaded") : "loading";
      return ok({ model, phase, bytes_loaded: Math.round(total * fraction), bytes_total: total, fraction, error: null });
    }
    case "GET /admin/endpoints":
      return ok(endpoints());
    case "GET /admin/downloads":
      return ok(downloadList());
    case "POST /admin/downloads": {
      const source = (body as Json | null)?.["source"];
      const job = { id: nextDownload, source: typeof source === "string" ? source : "demo/Model-GGUF:Q4_K_M", started: Date.now() };
      nextDownload += 1;
      downloads.push(job);
      return ok(list(downloadList()["downloads"]).find((row) => row["id"] === job.id) ?? { id: job.id, source: job.source, status: "running" });
    }
    case "GET /admin/requests":
      return ok({
        status: "ready",
        server_time: nowSeconds(),
        active_model: "qwen8",
        context_length: 32768,
        active_requests: 0,
        queue: { capacity: 1, active: 0, queued: 0, free: 1 },
        enabled: true,
        entries: requests.map((entry) => ({ ...entry, prompt: undefined, reply: undefined })),
      });
    case "DELETE /admin/requests": {
      requests = [];
      return ok({ cleared: true });
    }
    case "GET /admin/logs":
      return ok(logs(query));
    case "GET /admin/logs/sources":
      return ok(sampleLogSources());
    case "POST /v1/chat/completions":
      return chat(body);
    default:
      break;
  }
  if (method === "GET" && path.startsWith("/admin/requests/")) {
    const id = decodeURIComponent(path.slice("/admin/requests/".length));
    const found = requests.find((entry) => entry["id"] === id);
    return found === undefined ? { status: 404, body: { error: { message: "That request is no longer kept.", type: "invalid_request_error" } } } : ok(found);
  }
  if (method === "POST" && path.startsWith("/admin/endpoints/")) {
    const id = decodeURIComponent(path.slice("/admin/endpoints/".length));
    const sent = (body ?? {}) as Json;
    // A key alone, from Secrets (S-16.27): the connection is kept as it is.
    if (Object.keys(sent).length === 1 && "api_key" in sent) {
      const answered = stageKey(`endpoint.${id}.api_key`, "(new key)");
      return { ...answered, body: { ...(answered.body as Json), endpoint: { id, status: "set", hint: DEMO_KEY_HINT, pending: "changed" } } };
    }
    const doc = toStage();
    const rest = list(doc["endpoint"]).filter((entry) => entry["id"] !== id);
    doc["endpoint"] = [...rest, { id, protocol: sent["protocol"] ?? "openai", base_url: sent["base_url"] ?? "", api_key: "***" }];
    revision += 1;
    return ok({ staged: stagedFiles(), revision: rev(), endpoint: { id, status: "set", hint: DEMO_KEY_HINT, pending: "added" } });
  }
  if (method === "DELETE" && path.startsWith("/admin/api-keys/")) {
    const id = decodeURIComponent(path.slice("/admin/api-keys/".length));
    namedKeys = namedKeys.filter((key) => key["id"] !== id);
    return ok({ revoked: id });
  }
  if (method === "DELETE" && path.startsWith("/admin/endpoints/")) {
    const id = decodeURIComponent(path.slice("/admin/endpoints/".length));
    const doc = toStage();
    doc["endpoint"] = list(doc["endpoint"]).filter((entry) => entry["id"] !== id);
    doc["model"] = list(doc["model"]).filter((model) => !list(model["endpoints"]).includes(id as unknown as Json));
    revision += 1;
    return ok({ staged: stagedFiles(), revision: rev(), removed: { endpoint: id, models: [] } });
  }
  return undefined;
}
