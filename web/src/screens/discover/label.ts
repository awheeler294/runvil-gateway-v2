// Quant labels read from file names (S-9.14) and which files are model
// files (S-17.16, S-15.29), as the Gateway reads them, for the "Fits my
// machine" filter (S-20.17): it adds up each label's files to find a repo's
// smallest version before the version list is asked.

/** Whether `code` is an ASCII digit. */
const digit = (code: string | undefined): boolean => code !== undefined && code >= "0" && code <= "9";

/** Whether `code` is an ASCII letter, digit or `_`. */
const word = (code: string | undefined): boolean => code !== undefined && /^[A-Za-z0-9_]$/.test(code);

/** The end of `literal` at `at` (letter case ignored), or `undefined`. */
function literal(text: string, at: number, wanted: string): number | undefined {
  return text.slice(at, at + wanted.length).toLowerCase() === wanted ? at + wanted.length : undefined;
}

/** The end of one or more digits at `at`, or `undefined`. */
function digits(text: string, at: number | undefined): number | undefined {
  if (at === undefined) {
    return undefined;
  }
  let end = at;
  while (digit(text[end])) {
    end += 1;
  }
  return end > at ? end : undefined;
}

/** The end of letters, digits and `_` from `at` (maybe none). */
function rest(text: string, at: number): number {
  let end = at;
  while (word(text[end])) {
    end += 1;
  }
  return end;
}

/** [`rest`], at least one. */
function someRest(text: string, at: number | undefined): number | undefined {
  if (at === undefined) {
    return undefined;
  }
  const end = rest(text, at);
  return end > at ? end : undefined;
}

/** A quant may start at `at`. */
const starts = (text: string, at: number): boolean => at === 0 || "-_./\\ ".includes(text[at - 1] ?? "");

/** A quant may end at `at`. */
const ends = (text: string, at: number): boolean => at === text.length || "-./\\".includes(text[at] ?? "");

/** The end of a `-<n>[.<n>]bpw` suffix at `at`, or `undefined`. */
function bpw(text: string, at: number): number | undefined {
  let end = digits(text, literal(text, at, "-"));
  if (end === undefined) {
    return undefined;
  }
  const dot = literal(text, end, ".");
  if (dot !== undefined) {
    end = digits(text, dot);
  }
  return end === undefined ? undefined : literal(text, end, "bpw");
}

/** The pattern's forms at `at`: each match's end and whether it is a float type. */
function forms(text: string, at: number): [number, boolean][] {
  const whole = (end: number | undefined): number | undefined => (end === text.length ? end : undefined);
  const after = (end: number | undefined, wanted: string): number | undefined =>
    end === undefined ? undefined : literal(text, end, wanted);
  const q = digits(text, literal(text, at, "q"));
  const mx = literal(text, at, "mxfp");
  const nv = literal(text, at, "nvfp");
  const found: [number | undefined, boolean][] = [
    [whole(mx === undefined ? undefined : rest(text, mx)), false],
    [whole(nv === undefined ? undefined : rest(text, nv)), false],
    [someRest(text, after(digits(text, literal(text, at, "iq")), "_")), false],
    [digits(text, after(digits(text, literal(text, at, "tq")), "_")), false],
    [someRest(text, after(q, "_k_")), false],
    [digits(text, after(q, "_")), false],
    [after(q, "_k"), false],
    [literal(text, at, "bf16"), true],
    [literal(text, at, "f16"), true],
    [literal(text, at, "f32"), true],
  ];
  return found.filter((one): one is [number, boolean] => one[0] !== undefined);
}

/** A quant at `at`: its end and whether it is a float type. */
function quantAt(text: string, at: number): [number, boolean] | undefined {
  const tryFrom = (core: number): [number, boolean] | undefined => {
    for (const [end, float] of forms(text, core)) {
      const suffix = bpw(text, end);
      const last = suffix !== undefined && ends(text, suffix) ? suffix : end;
      if (ends(text, last)) {
        return [last, float];
      }
    }
    return undefined;
  };
  const core = literal(text, at, "ud-") ?? at;
  return tryFrom(core) ?? (core !== at ? tryFrom(at) : undefined);
}

/** The first quant in `text`, preferring one that is not a float type. */
function firstQuant(text: string): string | undefined {
  const found: { text: string; float: boolean }[] = [];
  let at = 0;
  while (at < text.length) {
    const quant = starts(text, at) ? quantAt(text, at) : undefined;
    if (quant === undefined) {
      at += 1;
    } else {
      found.push({ text: text.slice(at, quant[0]), float: quant[1] });
      at = quant[0];
    }
  }
  return (found.find((one) => !one.float) ?? found[0])?.text;
}

/** A file name without its extension and its `-NNNNN-of-NNNNN` part. */
function stem(name: string): string {
  const dot = name.lastIndexOf(".");
  const bare = dot >= 0 ? name.slice(0, dot) : name;
  return /-\d{5}-of-\d{5}$/.test(bare) ? bare.slice(0, -15) : bare;
}

/** A file's quant label (S-9.14): from its name, else its folders, nearest first, else its name's last `-` part. */
export function fileLabel(path: string): string {
  const parts = path.split("/");
  const name = stem(parts.pop() ?? "");
  const fromFolders = (): string | undefined => {
    for (const folder of [...parts].reverse()) {
      const found = firstQuant(folder);
      if (found !== undefined) {
        return found;
      }
    }
    return undefined;
  };
  return firstQuant(name) ?? fromFolders() ?? name.split("-").pop() ?? name;
}

/** Whether `stem` (a helper's name without `.gguf`) names a helper: S-15.29. */
function isHelper(lower: string): boolean {
  const parts = lower.split("/");
  const name = parts.pop() ?? "";
  const folder = parts.pop() ?? "";
  const bare = stem(name);
  const dspark = bare.lastIndexOf("-dspark-");
  const quant = dspark >= 0 ? bare.slice(dspark + "-dspark-".length) : "";
  const isQuant = quant !== "" && quantAt(quant, 0)?.[0] === quant.length;
  return (
    ["mtp-", "dspark-", "dflash-", "eagle3-", "lilicorr-"].some((start) => name.startsWith(start)) ||
    folder === "mtp" ||
    folder === "dspark" ||
    isQuant
  );
}

/**
 * Whether `path` is a model file (S-17.16): a `.gguf` file with a safe path
 * that is not a projector (`mmproj` in its name), a calibration file (a
 * name starting `imatrix`) or a helper file (S-15.29).
 */
export function isModelFile(path: string): boolean {
  const lower = path.toLowerCase();
  const parts = lower.split("/");
  const name = parts[parts.length - 1] ?? "";
  const safe = parts.every((part) => part !== "" && part !== "." && part !== ".." && !part.includes("\\"));
  return safe && name.endsWith(".gguf") && name.length > 5 && !name.includes("mmproj") && !name.startsWith("imatrix") && !isHelper(lower);
}
