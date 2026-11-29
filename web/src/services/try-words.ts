// "Are you sure?" for a changing route (E-2.4; the owner's decision 537,
// decisions 549 and 550; the approved sketch sketches/api-try-it.html):
// what will change, in plain words, by route, and the exact request. The
// sketch's routes have their own words (replacing or changing a settings
// section, removing a connection, Apply, loading a model); any other route
// says the first sentence of its own description, then when it takes
// effect. Red for routes marked x-destructive (decision 550), with "Yes,
// apply now" for Apply. A POST that changes no settings (milestone 17.3; the
// owner's decision 537, rule 6) gets the lighter question, never red: it
// changes no settings, and what it still does (a chat runs the model and an
// online provider may charge, Brave may charge for a search, …). The sign-in shows only as "(this page's sign-in,
// not shown)"; no key is ever in the request (core/typed-keys.ts).

import type { RouteRow, SignIn } from "./api-docs.ts";
import { KEEP } from "../core/typed-keys.ts";

/** What "Are you sure?" reads of a route. */
export type SureRoute = Pick<RouteRow, "key" | "method" | "path" | "description" | "signIn" | "marks" | "tryIt">;

/** What will be sent: the address, the headers and the body text. */
export interface Sent {
  readonly address: string;
  readonly headers: Readonly<Record<string, string>>;
  readonly body: string | null;
}

/** "Are you sure?" as shown. */
export interface Sure {
  /** What will change, in plain words. */
  readonly words: string;
  /** The red edge and red button (x-destructive). */
  readonly red: boolean;
  /** The button that sends it. */
  readonly yes: string;
  /** The exact request. */
  readonly request: string;
}

/** The exact request: the method and address, the headers, the sign-in (not shown) and the body. */
export function requestText(method: string, sent: Sent, signIn: SignIn): string {
  const lines = [`${method} ${sent.address}`];
  for (const [name, value] of Object.entries(sent.headers)) {
    lines.push(`${name}: ${value}`);
  }
  if (sent.body !== null) {
    lines.push("Content-Type: application/json");
  }
  if (signIn !== "open") {
    lines.push("Cookie: (this page's sign-in, not shown)");
  }
  return sent.body === null ? lines.join("\n") : `${lines.join("\n")}\n\n${sent.body}`;
}

/** `text`'s first sentence (up to the first ". "). */
function firstSentence(text: string): string {
  const end = text.indexOf(". ");
  return end === -1 ? text : text.slice(0, end + 1);
}

/** The body's fields, or none. */
function bodyFields(body: string | null): [string, unknown][] {
  try {
    const value: unknown = JSON.parse(body ?? "null");
    return value !== null && typeof value === "object" && !Array.isArray(value) ? Object.entries(value) : [];
  } catch {
    return [];
  }
}

/** A field of a merge patch in plain words. */
function item([name, value]: [string, unknown]): string {
  if (value === null) {
    return `${name} goes back to its default`;
  }
  return value === KEEP ? `${name} keeps its current key` : `${name} becomes ${JSON.stringify(value)}`;
}

/** What a POST that changes no settings still does when `sent` (the owner's decision 537, rule 6). */
function lightWords(route: SureRoute, sent: Sent): string {
  switch (route.key) {
    case "POST /v1/chat/completions":
    case "POST /v1/completions":
    case "POST /v1/messages":
    case "POST /v1/responses": {
      const model = bodyFields(sent.body).find(([name]) => name === "model")?.[1];
      const named = typeof model === "string" ? model : "named in the body";
      return `This changes no settings, but it runs the model ${named} to write a reply. For an online model, the provider may charge for it.`;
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
  const own = route.description === "—" ? "" : firstSentence(route.description);
  return own === "" ? "This changes no settings." : `This changes no settings. ${own}`;
}

/** What `route` will change when `sent`; `values` are the boxes typed, by id. */
function changeWords(route: SureRoute, sent: Sent, values: Readonly<Record<string, string>>, later: string): string {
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
  const staged = route.marks.some((mark) => mark.kind === "staged");
  const own = route.description === "—" ? "" : firstSentence(route.description);
  if (staged) {
    return `${own || "This stages a change."}${later}`;
  }
  return own === "" ? "This changes something straight away." : `${own} This happens straight away.`;
}

/** "Are you sure?" for sending `sent` to `route`; `values` are the boxes typed; `onDocs` on the `/docs` page. */
export function sureOf(route: SureRoute, sent: Sent, values: Readonly<Record<string, string>>, onDocs: boolean): Sure {
  const later = onDocs
    ? " It takes effect only when you press Apply on the Settings page."
    : " It takes effect only when you press Apply; until then it waits in the orange bar, and you can throw it away there.";
  const red = route.tryIt.offered && route.tryIt.kind === "red";
  const light = route.tryIt.offered && route.tryIt.kind === "light";
  return {
    words: light ? lightWords(route, sent) : changeWords(route, sent, values, later),
    red,
    yes: route.key === "POST /admin/config-apply" ? "Yes, apply now" : "Yes, send it",
    request: requestText(route.method, sent, route.signIn),
  };
}
