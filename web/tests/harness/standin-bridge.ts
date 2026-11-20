// The stand-in Workshop's side of the panel's message bridge, run in the
// stand-in's parent page. It copies Workshop's own
// gateway-config-panel.ts, gateway-config-bridge.ts and gateway-config-api.ts
// (web/WORKSHOP-PANEL.md). The function is sent to the browser as its source
// text, so it uses nothing from outside its own body.

/** Sets up the panel's iframe and the bridge in the stand-in's page. */
export function standInBridge(): void {
  const origin = window.location.origin;
  const actions: string[] = [];
  Reflect.set(window, "rvStandInActions", actions);

  const frame = document.getElementById("panel");
  if (frame instanceof HTMLIFrameElement) {
    frame.src = `/gateway/config/?mode=panel&bridge=${encodeURIComponent(origin)}`;
  }

  const forwardRequest = async (
    method: string,
    path: string,
    body: string | null,
  ): Promise<{ status: number; contentType: string | null; body: string }> => {
    if (!path.startsWith("/")) {
      return { status: 403, contentType: null, body: "" };
    }
    const upper = method.toUpperCase();
    const init: RequestInit = { method: upper };
    if (["POST", "PUT", "PATCH"].includes(upper)) {
      init.headers = { "Content-Type": "application/json" };
    }
    if (body !== null) {
      init.body = body;
    }
    try {
      const response = await fetch(`/gateway/api${path}`, init);
      return {
        status: response.status,
        contentType: response.headers.get("content-type"),
        body: await response.text(),
      };
    } catch {
      return { status: 0, contentType: null, body: "" };
    }
  };

  window.addEventListener("message", (event: MessageEvent) => {
    void (async () => {
      if (event.origin !== origin) {
        return;
      }
      const data: unknown = event.data;
      if (data === null || typeof data !== "object") {
        return;
      }
      const message = data as Record<string, unknown>;
      const reply = (answer: unknown): void => {
        (event.source as Window | null)?.postMessage(answer, origin);
      };
      switch (message["type"]) {
        case "rv-bridge-ready":
          reply({ type: "rv-context", theme: "dark", route: "#/local" });
          return;
        case "rv-api": {
          const { id, method, path, body } = message;
          if (typeof id !== "string" || typeof method !== "string" || typeof path !== "string") {
            return;
          }
          const result = await forwardRequest(method, path, typeof body === "string" ? body : null);
          reply({ type: "rv-api-result", id, ...result });
          return;
        }
        case "rv-action": {
          const action = message["action"];
          if (action === "apply" || action === "revert" || action === "download-started") {
            actions.push(action);
          }
          return;
        }
        default:
          return;
      }
    })();
  });
}
