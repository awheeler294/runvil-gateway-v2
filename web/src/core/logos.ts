// A provider's or a connection's mark, on Add a model, Remote (S-20.19)
// and the Remote page (S-20.14), shared by both (decisions 477 and 478):
// the real logo for the seven providers with one from an allowed source
// (web/src/icons/providers/README.md, LEGAL-LIST.md rows 1 to 7),
// copied unchanged into the page's files by build.ts and shown as an
// image, never recoloured, stretched or framed; every other provider
// keeps the two-letter mark. OpenAI's black logo and Baidu's blue sit on a
// light tile, the white ones on the design's dark tile; Soniox's square
// icon keeps rounded corners. No logo is shown larger than Runvil's own
// mark in the title bar.

/** Runvil's own mark in the title bar, in pixels (frame.ts). */
export const RUNVIL_MARK_SIZE = 32;

/** A logo's size in the providers list and in a provider's panel. */
export const LIST_SIZE = 24;
export const PANEL_SIZE = 32;

/** A provider's mark: its logo on its tile, or two letters. */
export type Mark =
  | {
      readonly kind: "logo";
      /** The page's own file, by a relative address (C-8.1). */
      readonly file: string;
      readonly tile: "light" | "dark";
      /** Rounded corners on the logo itself (Soniox's rule). */
      readonly rounded: boolean;
    }
  | { readonly kind: "letters"; readonly text: string };

/** The providers with a logo, by their sheet name, and the tile each needs. */
const LOGOS: Readonly<Record<string, { readonly tile: "light" | "dark"; readonly rounded?: true }>> = {
  openai: { tile: "light" },
  baidu: { tile: "light" },
  openrouter: { tile: "dark" },
  mistral: { tile: "dark" },
  elevenlabs: { tile: "dark" },
  deepgram: { tile: "dark" },
  soniox: { tile: "dark", rounded: true },
};

/** The first two letters or digits of `shown` (else of `name`), in capitals. */
export function letters(shown: string, name = ""): string {
  for (const text of [shown, name]) {
    const found = text.match(/[\p{L}\p{N}]/gu);
    if (found !== null) {
      return found.slice(0, 2).join("").toUpperCase();
    }
  }
  return "";
}

/** The mark of provider `name` (its sheet name), shown as `displayName`. */
export function markOf(name: string, displayName: string): Mark {
  const logo = Object.hasOwn(LOGOS, name) ? LOGOS[name] : undefined;
  if (logo !== undefined) {
    return { kind: "logo", file: `icons/providers/${name}.svg`, tile: logo.tile, rounded: logo.rounded === true };
  }
  return { kind: "letters", text: letters(displayName, name) };
}
