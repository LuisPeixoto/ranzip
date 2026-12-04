// Strings that are code, not text: utility class lists, CSS selectors and media queries, key names and SVG path data. The text lint
// does not ask for them to be translated, and the catalogue test refuses to hold them, because a translated one breaks the interface
// (a selector stops matching, a key stops being recognised) without any sentence looking wrong.

const UTILITY_PREFIX =
  /^(?:[a-z-]+:)*!?-?(?:bg|text|border|rounded|ring|shadow|p|px|py|pt|pb|pl|pr|m|mx|my|mt|mb|ml|mr|w|h|size|gap|flex|grid|items|justify|opacity|z|min-w|max-w|min-h|max-h|outline|surface|hover|focus-visible)[-:]/;
const SINGLE_UTILITIES = new Set(
  "absolute relative fixed sticky static block inline hidden contents flex grid grow shrink truncate italic underline uppercase lowercase capitalize raised border rounded shadow ring outline invisible visible".split(" "),
);
const SELECTOR = /:not\(|^[a-z*]*\[[a-z-]+(?:[~|^$*]?=[^\]]*)?\]/;
const TAG_LIST = /^(?:a|button|input|select|textarea)(?:,\s*(?:a|button|input|select|textarea))+$/;
const MEDIA_QUERY = /^\((?:prefers-[a-z-]+|min-width|max-width|min-height|max-height|hover|pointer|orientation)\s*:\s*[\w-]+\)$/;
const KEY_NAME = /^Arrow(?:Up|Down|Left|Right)?$/;

/** A list of utility classes: every word looks like one, and at least one has a prefix no sentence has. */
function isClassList(text) {
  const words = text.trim().split(/\s+/);
  if (words.some((w) => /^\p{Lu}/u.test(w) || /[.,;!?]$/.test(w))) return false;
  if (!words.every((w) => SINGLE_UTILITIES.has(w) || /[-:/[\]]/.test(w))) return false;
  const prefixed = words.filter((w) => UTILITY_PREFIX.test(w));
  // One word on its own must also carry a value (`h-4`, `bg-accent`), so that a hyphenated word is not taken for a class.
  return words.length > 1 ? prefixed.length > 0 : /^(?:bg|text|size|h|w|p|px|py)-(?:\d|\[|accent|err|ok|warn|info|muted|line|panel|fg|bg)/.test(words[0]);
}

/** The `d` of an SVG path: it starts with a move command and is mostly numbers. */
function isPathData(text) {
  const t = text.trim();
  if (!/^[Mm]\s?-?[\d.]/.test(t) || t.length < 20) return false;
  const digits = (t.match(/[\d.]/g) ?? []).length;
  return digits / t.length > 0.4 && !/\p{L}{4,}/u.test(t);
}

/** True when this string is code that must stay as it is in every language. */
export function isCode(text) {
  const t = text.trim();
  if (!t) return false;
  return MEDIA_QUERY.test(t) || KEY_NAME.test(t) || TAG_LIST.test(t) || SELECTOR.test(t) || isPathData(t) || isClassList(t);
}

/** Methods whose string arguments are selectors or queries for the browser. */
export const DOM_QUERIES = new Set(["querySelector", "querySelectorAll", "matches", "closest", "matchMedia"]);
