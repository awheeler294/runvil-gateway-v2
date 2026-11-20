// A stand-in for Workshop's Gateway panel (R-72, C-8.2, C-8.4), on a second
// loopback port. It does what Workshop's own code does (web/WORKSHOP-PANEL.md):
// it serves the page under /gateway/config/ from the Gateway with its own
// frameable policy, iframes /gateway/config/?mode=panel&bridge=<its origin>,
// answers the bridge with the same shapes and origin checks, and forwards
// `rv-api` calls to the Gateway with the key, through the same allow-list.

import { type IncomingMessage, type ServerResponse, createServer } from "node:http";
import type { AddressInfo } from "node:net";

import { standInBridge } from "./standin-bridge.ts";
import type { TestGateway } from "./gateway.ts";

/** Workshop's policy for its own pages (its `csp.rs`, `POLICY`). */
const POLICY =
  "default-src 'self'; script-src 'self'; style-src 'self' 'unsafe-inline'; " +
  "connect-src 'self' ipc: http://ipc.localhost ws://127.0.0.1:* ws://localhost:* ws://[::1]:*; " +
  "img-src 'self' data: blob: https:; worker-src 'self'; object-src 'none'; base-uri 'none'; " +
  "frame-ancestors 'none'";

/** Workshop's policy for the proxied page (`POLICY_FRAMEABLE`). */
const POLICY_FRAMEABLE = POLICY.replace("frame-ancestors 'none'", "frame-ancestors 'self'");

/** The stand-in's parent page: the panel's iframe, about the size Workshop's
 * panel gives it, and the bridge script. */
const PARENT_PAGE = `<!doctype html>
<html lang="en"><head><meta charset="utf-8"><title>Stand-in Workshop</title>
<script src="/standin/bridge.js" defer></script></head>
<body style="margin:0"><iframe id="panel" title="Gateway Config" sandbox="allow-scripts allow-same-origin"
style="width:1200px;height:680px;border:0"></iframe></body></html>
`;

/** The bridge script, compiled from `standInBridge`. */
const BRIDGE_SCRIPT = `(${standInBridge.toString()})();\n`;

/** A running stand-in. */
export interface StandIn {
  /** `http://127.0.0.1:<port>`. */
  readonly origin: string;
  /** Stops it. */
  close(): Promise<void>;
}

/** Whether `path` has a `.` or `..` segment or a backslash. */
function hasNormalizingSegment(path: string): boolean {
  return path.split("/").some((part) => part === "." || part === ".." || part.includes("\\"));
}

/** Workshop's `forward_allowed`: what `/gateway/api/...` forwards. */
export function forwardAllowed(method: string, path: string): boolean {
  if (hasNormalizingSegment(path)) {
    return false;
  }
  if (path.startsWith("/admin/")) {
    return !(method === "GET" && path === "/admin/progress");
  }
  if (method === "GET") {
    return path === "/v1/cache";
  }
  if (method === "DELETE") {
    const digest = path.startsWith("/v1/cache/") ? path.slice("/v1/cache/".length) : "";
    return /^[0-9a-fA-F]{64}$/.test(digest);
  }
  return false;
}

/** Reads a request's body. */
async function body(request: IncomingMessage): Promise<Buffer> {
  const chunks: Buffer[] = [];
  for await (const chunk of request) {
    chunks.push(chunk as Buffer);
  }
  return Buffer.concat(chunks);
}

/** Calls the Gateway with the key, as Workshop's `client.forward` does. */
async function forward(
  gateway: TestGateway,
  method: string,
  pathAndQuery: string,
  sent: Buffer | null,
): Promise<{ status: number; contentType: string | null; body: Buffer }> {
  const headers: Record<string, string> = { authorization: `Bearer ${gateway.apiKey}` };
  const init: RequestInit = { method, headers, redirect: "follow" };
  if (sent !== null && sent.length > 0) {
    headers["content-type"] = "application/json";
    init.body = new Uint8Array(sent);
  }
  const answer = await fetch(`${gateway.origin}${pathAndQuery}`, init);
  return {
    status: answer.status,
    contentType: answer.headers.get("content-type"),
    body: Buffer.from(await answer.arrayBuffer()),
  };
}

/** Sends an answer with Workshop's policy. */
function send(
  response: ServerResponse,
  status: number,
  contentType: string | null,
  content: Buffer | string,
  extra: Record<string, string> = {},
  policy = POLICY,
): void {
  const headers: Record<string, string> = { "content-security-policy": policy, ...extra };
  if (contentType !== null) {
    headers["content-type"] = contentType;
  }
  response.writeHead(status, headers);
  response.end(content);
}

/** Answers one request. */
async function answer(
  gateway: TestGateway,
  origin: string,
  request: IncomingMessage,
  response: ServerResponse,
): Promise<void> {
  const url = new URL(request.url ?? "/", origin);
  const method = request.method ?? "GET";
  const path = url.pathname;
  const denied = '{"error":{"message":"forward denied","code":"forward_denied"}}';
  if (method === "GET" && path === "/") {
    send(response, 200, "text/html; charset=utf-8", PARENT_PAGE);
  } else if (method === "GET" && path === "/standin/bridge.js") {
    send(response, 200, "text/javascript; charset=utf-8", BRIDGE_SCRIPT);
  } else if (method === "GET" && path === "/gateway/origin") {
    send(response, 200, "application/json", JSON.stringify({ origin: gateway.origin }));
  } else if (method === "GET" && path.startsWith("/gateway/config/")) {
    const rest = path.slice("/gateway/config/".length);
    if (hasNormalizingSegment(`/config/${rest}`)) {
      send(response, 403, "application/json", denied);
      return;
    }
    const got = await forward(gateway, "GET", `/config/${rest}`, null);
    send(response, got.status, got.contentType, got.body, { "cache-control": "no-cache" }, POLICY_FRAMEABLE);
  } else if (path.startsWith("/gateway/api/")) {
    const target = path.slice("/gateway/api".length);
    if (!forwardAllowed(method, target)) {
      send(response, 403, "application/json", denied);
      return;
    }
    const got = await forward(gateway, method, `${target}${url.search}`, await body(request));
    send(response, got.status, got.contentType, got.body);
  } else {
    send(response, 404, "text/plain; charset=utf-8", "not found");
  }
}

/** Starts a stand-in Workshop for `gateway` on a free loopback port. */
export async function startStandIn(gateway: TestGateway): Promise<StandIn> {
  let origin = "";
  const server = createServer((request, response) => {
    answer(gateway, origin, request, response).catch((error: unknown) => {
      if (!response.headersSent) {
        send(response, 502, "text/plain; charset=utf-8", String(error));
      } else {
        response.destroy();
      }
    });
  });
  await new Promise<void>((done) => server.listen(0, "127.0.0.1", done));
  origin = `http://127.0.0.1:${(server.address() as AddressInfo).port}`;
  return {
    origin,
    close: () =>
      new Promise((done, fail) => {
        server.closeAllConnections();
        server.close((error) => (error === undefined ? done() : fail(error)));
      }),
  };
}
