// When a choice about old tasks can destroy history, so it is asked first. Pure: the node tests read it.

export interface Retention {
  days: number | null;
  mode: "compact" | "delete";
}

/** A shorter period, or turning deletion on: `ranzip serve` applies what is saved once a day. */
export const destroys = (saved: Retention | null, next: Retention): boolean =>
  next.mode === "delete" && next.days !== null && (saved?.mode !== "delete" || saved.days === null || next.days < saved.days);
