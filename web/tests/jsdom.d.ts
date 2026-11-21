// The one part of jsdom the Node tests use (src/core/card.test.ts,
// OVERNIGHT-DECISIONS.md entry 66): a document to clean model cards in
// without Chrome. Written here because jsdom's own type package does not
// pass this project's strict check; jsdom is a test tool and never reaches
// the page.

declare module "jsdom" {
  export class JSDOM {
    constructor(html?: string);
    readonly window: Window & typeof globalThis;
  }
}
