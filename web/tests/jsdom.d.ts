// The one part of jsdom the Node tests use (src/core/card.test.ts,
// OVERNIGHT-DECISIONS.md entry 66): a document to clean model cards in
// without Chrome. Written here because jsdom's own type package does not
// pass this project's strict check; jsdom is a test tool and never reaches
// the page.

declare module "jsdom" {
  /** The options the tests pass: a page address, and running the page's scripts and event handlers. */
  export interface Options {
    url?: string;
    runScripts?: "dangerously" | "outside-only";
  }
  export class JSDOM {
    constructor(html?: string, options?: Options);
    readonly window: Window & typeof globalThis;
  }
}
