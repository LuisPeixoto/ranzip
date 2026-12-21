// The figures of the Home screen, from the runs it was given. Pure, tested in home.test.ts.
import type { Execution } from "./api.ts";

/** The start of the local day, `back` days before the day of `now`. */
export function dayStart(now: number, back = 0): number {
  const day = new Date(now);
  day.setHours(0, 0, 0, 0);
  day.setDate(day.getDate() - back);
  return day.getTime();
}

/** One figure per day, oldest first and today last, adding `of` each run into the day it was created. */
export function perDay<T extends Pick<Execution, "created_at">>(runs: readonly T[], now: number, days: number, of: (run: T) => number): number[] {
  const starts = Array.from({ length: days }, (_, i) => dayStart(now, days - 1 - i));
  const sums = starts.map(() => 0);
  for (const run of runs) {
    let at = starts.length - 1;
    while (at >= 0 && run.created_at < starts[at]) at -= 1;
    if (at >= 0) sums[at] += of(run);
  }
  return sums;
}

export type PartOfDay = "morning" | "afternoon" | "evening";

export function partOfDay(now: number): PartOfDay {
  const hour = new Date(now).getHours();
  return hour >= 5 && hour < 12 ? "morning" : hour >= 12 && hour < 18 ? "afternoon" : "evening";
}
