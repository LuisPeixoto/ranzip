// Which entries of the MCP catalogue are shown. A category is compared as the entry names it; "every category" is no category at all,
// never a word, so the filter works in every language.
import type { CatalogEntry } from "./api.ts";

/** Every category. */
export const ANY_CATEGORY = "";

/** The categories of these entries, in the order they first appear. */
export const categoriesOf = (entries: Pick<CatalogEntry, "category">[]): string[] => [...new Set(entries.map((e) => e.category))];

/** The entries of a category (or of any) that hold every word typed, in the name, the summary or the category. */
export function filterCatalogue<T extends Pick<CatalogEntry, "name" | "summary" | "category">>(entries: T[], category: string, query: string): T[] {
  const words = query.trim().toLowerCase();
  return entries.filter((e) => (category === ANY_CATEGORY || e.category === category) && (!words || `${e.name} ${e.summary} ${e.category}`.toLowerCase().includes(words)));
}
