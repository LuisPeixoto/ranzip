// The pictures of agents and teams (ADR-0084): each is read once, by its hash, and shared by every face that shows it. A hash
// names fixed bytes, so what was read never changes.
import { pictureGet } from "../api.ts";

class Pictures {
  /** The address of each picture read so far; null for one that is not here. */
  known = $state<Record<string, string | null>>({});
  #asked = new Set<string>();

  /** Read a picture, unless it was read or asked for already. A failed read is tried again the next time. */
  want(hash: string): void {
    if (this.#asked.has(hash)) return;
    this.#asked.add(hash);
    pictureGet(hash).then(
      (url) => (this.known[hash] = url),
      () => this.#asked.delete(hash),
    );
  }

  /** Remember a picture that was just given, so it shows at once. */
  keep(hash: string, url: string): void {
    this.#asked.add(hash);
    this.known[hash] = url;
  }
}

export const pictures = new Pictures();
