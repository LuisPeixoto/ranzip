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

/** The mean time from start to finish of the completed runs, or `null` when there is none. */
export function averageTime(runs: readonly Pick<Execution, "state" | "created_at" | "updated_at">[]): number | null {
  const done = runs.filter((run) => run.state === "completed");
  return done.length ? done.reduce((sum, run) => sum + Math.max(0, run.updated_at - run.created_at), 0) / done.length : null;
}

/** How many runs the period of `days` days ending today has over the one before it. */
export function overPrevious(runs: readonly Pick<Execution, "created_at">[], now: number, days: number): number {
  const from = dayStart(now, days - 1);
  const before = dayStart(now, 2 * days - 1);
  return runs.filter((r) => r.created_at >= from).length - runs.filter((r) => r.created_at >= before && r.created_at < from).length;
}

export function finishedYesterday(runs: readonly Pick<Execution, "state" | "updated_at">[], now: number): number {
  const from = dayStart(now, 1);
  const to = dayStart(now);
  return runs.filter((r) => r.state === "completed" && r.updated_at >= from && r.updated_at < to).length;
}
