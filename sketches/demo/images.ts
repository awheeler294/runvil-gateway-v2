// The demo's pictures (milestone 17.9): the page sets its images by
// relative addresses (icons/…), which a file opened from disk could not
// find, and Add a model shows publishers' pictures from Hugging Face. Here
// every image address is turned into a copy inlined into the file
// (build.ts puts the page's own icons in `demo:images`), or a blank one,
// so no picture is ever asked for from anywhere.

import images from "demo:images";

/** A blank picture for anything the file has no copy of. */
const BLANK = "data:image/svg+xml,%3Csvg xmlns='http://www.w3.org/2000/svg' width='1' height='1'/%3E";

/** The inlined copy for `address`. */
function inlined(address: string): string {
  const text = address.trim();
  if (text.startsWith("data:") || text.startsWith("blob:")) {
    return text;
  }
  const key = text.replace(/^\.?\//, "");
  return (images as Record<string, string>)[key] ?? BLANK;
}

/** `srcset` with each address inlined. */
function inlinedSet(value: string): string {
  return value
    .split(",")
    .map((part) => {
      const [address = "", ...rest] = part.trim().split(/\s+/);
      return [inlined(address), ...rest].join(" ");
    })
    .join(", ");
}

/** Wraps the setter of `name` on images so every address set is inlined first. */
function wrap(name: "src" | "srcset", change: (value: string) => string): void {
  const own = Object.getOwnPropertyDescriptor(HTMLImageElement.prototype, name);
  if (own?.set === undefined || own.get === undefined) {
    return;
  }
  const { get, set } = own;
  Object.defineProperty(HTMLImageElement.prototype, name, {
    configurable: true,
    enumerable: own.enumerable ?? true,
    get(this: HTMLImageElement) {
      return get.call(this) as unknown;
    },
    set(this: HTMLImageElement, value: unknown) {
      set.call(this, change(String(value)));
    },
  });
}

/** Inlines every image address the page sets, by property or attribute. */
export function installImages(): void {
  wrap("src", inlined);
  wrap("srcset", inlinedSet);
  const setAttribute = Element.prototype.setAttribute;
  Element.prototype.setAttribute = function (this: Element, name: string, value: string): void {
    const lower = name.toLowerCase();
    if (this instanceof HTMLImageElement && (lower === "src" || lower === "srcset")) {
      setAttribute.call(this, name, lower === "src" ? inlined(value) : inlinedSet(value));
      return;
    }
    setAttribute.call(this, name, value);
  };
}
