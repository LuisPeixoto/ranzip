// Where the person has been, for the arrows of the top bar. Pure: the node tests read it.

/** A screen and, inside it, the thing that is open. `tab` is restored but does not make a place of its own. */
export interface Place {
  view: string;
  section: string | null;
  id: string | null;
  /** A second level: the run of a workflow. */
  sub: string | null;
  tab: string | null;
}

export interface History {
  entries: Place[];
  at: number;
}

/** How many places are remembered. */
export const HISTORY_LIMIT = 50;

export const EMPTY_HISTORY: History = { entries: [], at: -1 };

const same = (a: Place, b: Place) => a.view === b.view && a.section === b.section && a.sub === b.sub && (a.sub !== null || a.id === b.id);

/** Arriving somewhere. Being already there only keeps the newest tab; anywhere else drops what was ahead. */
export function visit(history: History, place: Place): History {
  const current = history.entries[history.at];
  if (current && same(current, place)) {
    return { at: history.at, entries: history.entries.map((entry, i) => (i === history.at ? place : entry)) };
  }
  const entries = [...history.entries.slice(0, history.at + 1), place].slice(-HISTORY_LIMIT);
  return { entries, at: entries.length - 1 };
}

export const canStep = (history: History, delta: -1 | 1): boolean => history.entries[history.at + delta] !== undefined;

/** Going back or forward. At either end nothing changes. */
export function step(history: History, delta: -1 | 1): History {
  return canStep(history, delta) ? { entries: history.entries, at: history.at + delta } : history;
}
