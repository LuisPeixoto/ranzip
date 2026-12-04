// An agent's short name: lowercase letters, digits and single hyphens, up to 48. The backend checks it again when it is saved.

export const SLUG_MAX = 48;

export const validSlug = (text: string): boolean => text.length <= SLUG_MAX && /^[a-z0-9]+(-[a-z0-9]+)*$/.test(text);

/** A short name made from a display name: accents dropped, anything else a hyphen. Empty when the name has no letter or digit. */
export function slugOf(name: string): string {
  return name
    .normalize("NFKD")
    .replace(/\p{M}/gu, "")
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+/, "")
    .slice(0, SLUG_MAX)
    .replace(/-+$/, "");
}

/** The short name suggested for a display name, numbered when it is taken. */
export function suggestSlug(name: string, taken: string[]): string {
  const base = slugOf(name);
  if (!base || !taken.includes(base)) return base;
  for (let n = 2; ; n++) {
    const tail = `-${n}`;
    const next = base.slice(0, SLUG_MAX - tail.length).replace(/-+$/, "") + tail;
    if (!taken.includes(next)) return next;
  }
}
