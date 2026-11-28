// The demo's stand-in for the Gateway (milestone 17.9). Loaded before the
// page starts, it replaces the browser's `fetch` so every call the real
// page makes is answered here, in memory, and nothing leaves the page:
// first by the demo's own state (state.ts), then by the example the
// Gateway's API description gives for that route. A route with neither is
// answered "not found" and listed in a red strip, so a gap is never silent.
// It also points the page's pictures at copies inlined into the file.

import openapi from "demo:openapi";
import schema from "demo:schema";

import { installImages } from "./images.ts";
import { type Reply, answer } from "./state.ts";

type Json = Record<string, unknown>;

/** Each documented route: its method, a pattern for its path, and its example answer. */
interface Documented {
  readonly method: string;
  readonly pattern: RegExp;
  readonly status: number;
  readonly example: unknown;
  readonly type: string | null;
}

/** A path template (`/admin/x/{id}`) as a pattern. */
function patternOf(template: string): RegExp {
  const escaped = template.replace(/[.*+?^$()|[\]\\]/g, "\\$&").replace(/\{[^}]+\}/g, "[^/]+");
  return new RegExp(`^${escaped}$`);
}

/** The first success answer's example for each documented route. */
function documented(): Documented[] {
  const found: Documented[] = [];
  const paths = (openapi as Json)["paths"] as Record<string, Record<string, Json>>;
  for (const [template, methods] of Object.entries(paths)) {
    for (const [method, operation] of Object.entries(methods)) {
      const responses = operation["responses"] as Record<string, Json> | undefined;
      if (responses === undefined) {
        continue;
      }
      const success = Object.entries(responses).find(([status]) => status.startsWith("2"));
      if (success === undefined) {
        continue;
      }
      const content = (success[1]["content"] ?? {}) as Record<string, Json>;
      const json = content["application/json"];
      let example: unknown = null;
      if (json !== undefined) {
        const examples = json["examples"] as Record<string, Json> | undefined;
        example = json["example"] ?? (examples === undefined ? null : Object.values(examples)[0]?.["value"] ?? null);
      }
      const type = json !== undefined ? "application/json" : (Object.keys(content)[0] ?? null);
      found.push({ method: method.toUpperCase(), pattern: patternOf(template), status: Number(success[0]), example, type });
    }
  }
  // Longer templates first, so `/admin/x/{id}` loses to `/admin/x/list`.
  return found.sort((a, b) => b.pattern.source.length - a.pattern.source.length);
}

const ROUTES = documented();

/** Made-up Hugging Face search results for Local's "Add a model" (the owner's request): public GGUF repos, invented counts. */
const SEARCH_ROWS: readonly (readonly [string, string, number, number])[] = [
  ["Qwen/Qwen3-8B-GGUF", "text-generation", 250000, 300],
  ["Qwen/Qwen3-4B-GGUF", "text-generation", 180000, 210],
  ["Qwen/Qwen3-30B-A3B-GGUF", "text-generation", 140000, 260],
  ["Qwen/Qwen2.5-Coder-7B-Instruct-GGUF", "text-generation", 120000, 190],
  ["ggml-org/gemma-3-1b-it-GGUF", "text-generation", 95000, 80],
  ["ggml-org/gemma-3-12b-it-GGUF", "image-text-to-text", 88000, 150],
  ["unsloth/Llama-3.2-3B-Instruct-GGUF", "text-generation", 160000, 170],
  ["bartowski/Meta-Llama-3.1-8B-Instruct-GGUF", "text-generation", 210000, 240],
  ["bartowski/Mistral-Nemo-Instruct-2407-GGUF", "text-generation", 75000, 120],
  ["bartowski/Phi-3.5-mini-instruct-GGUF", "text-generation", 64000, 90],
  ["unsloth/DeepSeek-R1-Distill-Qwen-7B-GGUF", "text-generation", 110000, 200],
  ["ggml-org/SmolVLM-500M-Instruct-GGUF", "image-text-to-text", 30000, 60],
  ["nomic-ai/nomic-embed-text-v1.5-GGUF", "feature-extraction", 70000, 110],
  ["ggml-org/whisper.cpp", "automatic-speech-recognition", 50000, 140],
];
const SEARCH_RESULTS = SEARCH_ROWS.map(([id, pipeline_tag, downloads, likes]) => ({
  id,
  downloads,
  likes,
  lastModified: "2025-05-01T00:00:00.000Z",
  pipeline_tag,
  tags: ["gguf", pipeline_tag],
}));

/** Routes answered with something other than their example. */
function special(method: string, path: string): Reply | undefined {
  if (method === "GET" && path === "/openapi.json") {
    return { status: 200, body: openapi };
  }
  if (method === "GET" && path === "/admin/schema") {
    return { status: 200, body: schema, type: "application/schema+json" };
  }
  if (method === "GET" && path.startsWith("/admin/hf/search?")) {
    const query = new URLSearchParams(path.slice("/admin/hf/search?".length));
    const q = (query.get("q") ?? "").toLowerCase();
    const tag = query.get("pipeline_tag");
    const found = SEARCH_RESULTS.filter((row) => (q === "" || row.id.toLowerCase().includes(q)) && (tag === null || row.pipeline_tag === tag));
    return { status: 200, body: found };
  }
  if (method === "GET" && /^\/admin\/hf\/model\/[^/]+\/[^/]+\/readme$/.test(path)) {
    return { status: 200, body: "# A demo model card\n\nMade-up text: in the real Gateway this is the model's own card from Hugging Face.\n", type: "text/markdown" };
  }
  if (method === "GET" && path === "/admin/logs/export") {
    // An empty ZIP file: just its end record.
    return { status: 200, body: new Uint8Array([80, 75, 5, 6, ...new Array<number>(18).fill(0)]), type: "application/zip" };
  }
  return undefined;
}

/** The strip listing routes the demo could not answer. */
function reportUnknown(method: string, path: string): void {
  console.warn(`Demo: no answer for ${method} ${path}`);
  let strip = document.getElementById("demo-unknown");
  if (strip === null) {
    strip = document.createElement("div");
    strip.id = "demo-unknown";
    strip.setAttribute("role", "alert");
    document.body.append(strip);
  }
  const line = document.createElement("div");
  line.textContent = `Demo: no made-up answer for ${method} ${path}`;
  strip.append(line);
}

/** The demo's answer to `method url` with `body`. */
function replyTo(method: string, url: string, body: unknown): Reply {
  const [pathPart = "", queryPart = ""] = url.split("?");
  const path = pathPart.replace(/^\.?\/?/, "/");
  const query = new URLSearchParams(queryPart);
  const own = special(method, path) ?? answer({ method, path, query, body });
  if (own !== undefined) {
    return own;
  }
  const route = ROUTES.find((known) => known.method === method && known.pattern.test(path));
  if (route !== undefined) {
    return route.type === "application/json" || route.type === null
      ? { status: route.status, body: route.example }
      : { status: route.status, body: "", type: route.type };
  }
  reportUnknown(method, path);
  return { status: 404, body: { error: { message: `The demo has no answer for ${method} ${path}.`, type: "invalid_request_error" } } };
}

/** The text of a request body, when it is one. */
async function bodyOf(init: RequestInit | undefined, request: Request | undefined): Promise<unknown> {
  let text: string | null = null;
  if (typeof init?.body === "string") {
    text = init.body;
  } else if (request !== undefined && request.method !== "GET" && request.method !== "HEAD") {
    text = await request.text();
  }
  if (text === null || text === "") {
    return null;
  }
  try {
    return JSON.parse(text) as unknown;
  } catch {
    return text;
  }
}

const wait = (ms: number): Promise<void> => new Promise((done) => setTimeout(done, ms));

/** The stand-in `fetch`: every call is answered here; nothing is sent. */
async function demoFetch(input: RequestInfo | URL, init?: RequestInit): Promise<Response> {
  const request = input instanceof Request ? input : undefined;
  const url = request?.url ?? (input instanceof URL ? input.href : String(input));
  const method = (init?.method ?? request?.method ?? "GET").toUpperCase();
  const body = await bodyOf(init, request);
  const reply = replyTo(method, url.replace(/^[a-z]+:\/\/[^/]*/i, ""), body);
  await wait(reply.delay ?? 80);
  if (init?.signal?.aborted === true) {
    throw new DOMException("The demo call was stopped.", "AbortError");
  }
  const type = reply.type ?? "application/json";
  const text = reply.body instanceof Uint8Array ? reply.body : typeof reply.body === "string" && reply.type !== undefined ? reply.body : JSON.stringify(reply.body);
  const status = reply.status === 204 ? 200 : reply.status;
  return new Response(text as BodyInit, { status, headers: { "content-type": type } });
}

/** Puts the stand-in in place and the pictures inline. */
export function installFake(): void {
  window.fetch = demoFetch;
  installImages();
  // A file opened from disk may refuse the router's address correction;
  // the same correction is then made by changing only the `#` part.
  const replace = history.replaceState.bind(history);
  history.replaceState = (data: unknown, unused: string, url?: string | URL | null): void => {
    try {
      replace(data, unused, url);
    } catch {
      if (typeof url === "string" && url.startsWith("#")) {
        window.location.replace(url);
      }
    }
  };
}

installFake();
