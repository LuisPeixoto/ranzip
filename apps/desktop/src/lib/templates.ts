// Finding a ready-made agent among many: by the words typed and by its kind of work. Pure; the list comes grouped already.
import type { Template, TemplateCategory } from "./api.ts";

export interface Group<T> {
  category: TemplateCategory;
  items: T[];
}

/** The templates that match what was typed (every word, in the name, the description or the skills), in their groups. */
export function groupTemplates<T extends Pick<Template, "name" | "description" | "skills" | "category">>(
  templates: T[],
  query: string,
  category: TemplateCategory | "all",
): Group<T>[] {
  const words = query.trim().toLowerCase().split(/\s+/).filter(Boolean);
  const groups: Group<T>[] = [];
  for (const item of templates) {
    if (category !== "all" && item.category !== category) continue;
    const text = [item.name, item.description, ...item.skills].join(" ").toLowerCase();
    if (!words.every((word) => text.includes(word))) continue;
    const last = groups.find((group) => group.category === item.category);
    if (last) last.items.push(item);
    else groups.push({ category: item.category, items: [item] });
  }
  return groups;
}
