// The page's side of Workshop's message bridge (C-8.2, S-20.4): it posts
// only to Workshop's origin, never "*", and reads only messages from that
// origin sent by its parent window.

/** A call's answer, as the Gateway (or Workshop for it) gave it. */
export interface Answer {
  /** The HTTP status; 0 when the Gateway could not be reached. */
  readonly status: number;
  /** The body, as text. */
  readonly body: string;
  /** Its `Content-Type`, or `null`. */
  readonly contentType: string | null;
}

/** The bridge to Workshop at `origin`. */
export class Bridge {
  private readonly pending = new Map<string, (answer: Answer) => void>();
  private next = 0;
  // Plain fields, not constructor parameter properties: the Node tests'
  // type check reaches this file and accepts only erasable syntax.
  private readonly origin: string;
  private readonly onRoute: (route: string) => void;

  /**
   * Listens to Workshop at `origin`; `onRoute` is told each `rv-context`'s
   * route. Call `start` to say the page is ready.
   */
  constructor(origin: string, onRoute: (route: string) => void) {
    this.origin = origin;
    this.onRoute = onRoute;
    window.addEventListener("message", (event) => this.receive(event));
  }

  /** Tells Workshop the page is ready (`rv-bridge-ready`). */
  start(): void {
    this.post({ type: "rv-bridge-ready" });
  }

  /** Makes one call through Workshop (`rv-api`); no time limit of its own. */
  call(method: string, path: string, body: string | null): Promise<Answer> {
    this.next += 1;
    const id = `rv-${this.next}`;
    return new Promise((done) => {
      this.pending.set(id, done);
      this.post({ type: "rv-api", id, method, path, body });
    });
  }

  /** Tells Workshop an action (`rv-action`, S-20.4); never answered. */
  action(action: string): void {
    this.post({ type: "rv-action", action });
  }

  private post(message: Record<string, unknown>): void {
    window.parent.postMessage(message, this.origin);
  }

  private receive(event: MessageEvent): void {
    if (event.origin !== this.origin || event.source !== window.parent || window.parent === window) {
      return;
    }
    const data: unknown = event.data;
    if (data === null || typeof data !== "object") {
      return;
    }
    const message = data as Record<string, unknown>;
    if (message["type"] === "rv-context") {
      const route = message["route"];
      this.onRoute(typeof route === "string" ? route : "");
    } else if (message["type"] === "rv-api-result") {
      this.result(message);
    }
  }

  private result(message: Record<string, unknown>): void {
    const id = message["id"];
    const done = typeof id === "string" ? this.pending.get(id) : undefined;
    if (done === undefined) {
      return;
    }
    this.pending.delete(id as string);
    const status = message["status"];
    const body = message["body"];
    const contentType = message["contentType"];
    done({
      status: typeof status === "number" && Number.isInteger(status) ? status : 0,
      body: typeof body === "string" ? body : "",
      contentType: typeof contentType === "string" ? contentType : null,
    });
  }
}
