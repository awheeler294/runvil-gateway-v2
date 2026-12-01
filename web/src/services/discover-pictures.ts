// The publishers whose picture failed to load (S-20.29): they are not asked
// again while the page is open. The one owner of this subject; Discover's
// list reads and writes it only through these functions.

const failed = new Set<string>();

/** Records that `owner`'s picture failed to load. Marking twice changes nothing. */
export function markPictureFailed(owner: string): void {
  failed.add(owner);
}

/** The publishers whose picture failed, to read. */
export function failedPictures(): ReadonlySet<string> {
  return failed;
}

/** Forgets every failure (for tests). */
export function resetPictures(): void {
  failed.clear();
}
