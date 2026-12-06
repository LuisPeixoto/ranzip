// Counts the places that need something kept going (the screen and the panel both show the conversation, which is kept fresh only while
// one of them does). Pure: the node tests read it, because a count that leaks is found only when something runs for ever.

export class Refs {
  #count = 0;
  readonly #first: () => void;
  readonly #last: () => void;

  constructor(first: () => void, last: () => void) {
    this.#first = first;
    this.#last = last;
  }

  /** How many places are counted now. */
  get count(): number {
    return this.#count;
  }

  /** Take a place. It is counted once `ready` has come true, and not at all if it was given back before that: whatever order the opening
   * and the closing happen in, a place is counted exactly while it is held. Returns the way to give it back, which may be called twice. */
  take(ready: Promise<unknown>): () => void {
    let given = false;
    let counted = false;
    void ready.then(
      () => {
        if (given) return;
        counted = true;
        if (++this.#count === 1) this.#first();
      },
      () => undefined,
    );
    return () => {
      if (given) return;
      given = true;
      if (counted && --this.#count === 0) this.#last();
    };
  }
}
