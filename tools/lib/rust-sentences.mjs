// Finds the sentences the Rust side writes that a person can read in the desktop app: refusals, validation problems, errors, why an
// approval is asked and what a call would do. `tools/backend-sentences.mjs` turns them into the table the interface translates them from.

/** String literals of a Rust source file with the code before each one, comments and test modules left out. */
export function literals(source) {
  const tests = source.search(/^#\[cfg\(test\)\]\s*\n(?:pub(?:\(crate\))? )?mod \w+\s*\{/m);
  const text = tests >= 0 ? source.slice(0, tests) : source;
  const out = [];
  let code = ""; // the code so far, with literals replaced by a mark, so contexts are not confused by what strings hold
  let i = 0;
  const unescape = (body) =>
    body
      .replace(/\\\r?\n\s*/g, "")
      .replace(/\\(n|t|r|0|\\|"|'|u\{([0-9a-fA-F]+)\})/g, (_, c, hex) => (hex ? String.fromCodePoint(parseInt(hex, 16)) : ({ n: "\n", t: "\t", r: "\r", 0: "\0" })[c] ?? c));
  while (i < text.length) {
    const rest = text.startsWith.bind(text);
    if (rest("//", i)) {
      const end = text.indexOf("\n", i);
      i = end < 0 ? text.length : end;
    } else if (rest("/*", i)) {
      const end = text.indexOf("*/", i + 2);
      i = end < 0 ? text.length : end + 2;
    } else if (/^b?r#*"/.test(text.slice(i, i + 8)) && !/[A-Za-z0-9_]/.test(text[i - 1] ?? "")) {
      const open = /^b?r(#*)"/.exec(text.slice(i, i + 40));
      const close = `"${open[1]}`;
      const start = i + open[0].length;
      const end = text.indexOf(close, start);
      out.push({ text: text.slice(start, end), before: code, at: i });
      code += "«»";
      i = end + close.length;
    } else if (text[i] === '"') {
      let j = i + 1;
      while (j < text.length && text[j] !== '"') j += text[j] === "\\" ? 2 : 1;
      out.push({ text: unescape(text.slice(i + 1, j)), before: code, at: i });
      code += "«»";
      i = j + 1;
    } else if (text[i] === "'" && /^'(\\.[^']*|[^\\'])'/.test(text.slice(i, i + 12))) {
      const m = /^'(\\.[^']*|[^\\'])'/.exec(text.slice(i, i + 12));
      code += "'c'";
      i += m[0].length;
    } else {
      code += text[i];
      i += 1;
    }
    if (code.length > 4000) code = code.slice(-3000);
  }
  for (const literal of out) literal.before = literal.before.slice(-300);
  return out;
}

/** The ways a sentence a person reads is made, as the code right before its literal. */
const CONTEXTS = [
  /(?:InvalidInput|Missing|Invalid|Unavailable|Refused|Failed|NotFound|Unreadable|Rejected|Permanent)\(\s*(?:format!\(\s*)?$/,
  /\b(?:invalid|bad|refuse|refused|missing|failed|fail|deny|no|Err)\(\s*(?:format!\(\s*)?$/,
  /UiError::message\(\s*(?:format!\(\s*)?$/,
  /\.ok_or(?:_else)?\(\s*(?:\|\|\s*)?(?:format!\(\s*)?$/,
  /\.map_err\(\s*\|\w+\|\s*(?:[\w:]+\(\s*)?format!\(\s*$/,
  /#\[error\(\s*$/,
  /\b(?:reason|note|warning|why|problem|sentence):\s*(?:Some\(\s*)?(?:format!\(\s*)?$/,
  /\bself\.ask\(\s*(?:format!\(\s*)?$/,
  /\breturn Some\(\s*(?:format!\(\s*)?$/,
  // The name of a field put inside a length or time-out sentence.
  /\b\w+_ok\(\s*&format!\(\s*$/,
];

/** The body of every `fn describe_call`, whose sentences are shown on approval cards, as ranges of the file. */
function describedRanges(source) {
  const ranges = [];
  for (const m of source.matchAll(/fn (?:describe_call|held_reason|trigger_label|describe\(&self\) -> String)[^{]*\{/g)) {
    let depth = 1;
    let i = m.index + m[0].length;
    for (; i < source.length && depth; i += 1) depth += source[i] === "{" ? 1 : source[i] === "}" ? -1 : 0;
    ranges.push([m.index, i]);
  }
  return ranges;
}

const WORDS = /\p{L}{2,}[^\p{L}]+\p{L}{2,}/u;

/** The template a literal stands for: format placeholders named, doubled braces undone. `null` when it is not a sentence. */
export function template(literal, formatted) {
  let positional = 0;
  const out = formatted
    ? literal.replace(/\{\{|\}\}|\{([A-Za-z_]\w*|\d+)?(?::[^{}]*)?\}/g, (whole, name) => {
        if (whole === "{{") return "{";
        if (whole === "}}") return "}";
        if (name === undefined) return `{a${(positional += 1)}}`;
        return /^\d+$/.test(name) ? `{a${Number(name) + 1}}` : `{${name}}`;
      })
    : literal;
  const words = out.replace(/\{\w+\}/g, " ");
  if (!WORDS.test(words)) return null;
  if (words.replace(/[^\p{L}]/gu, "").length < 6) return null;
  // Identifiers, paths, SQL and the like are not sentences a person reads.
  if (/^(SELECT|INSERT|UPDATE|DELETE|CREATE|PRAGMA|ALTER|DROP)\b/.test(out) || /^[a-z0-9_./:-]+$/.test(out)) return null;
  // A sentence starts with a capital, a quote, a value or a command in backquotes.
  if (!/^[\p{Lu}“"`{]/u.test(out) && !/[.?!]$/.test(out)) return null;
  return out;
}

/** The sentences of one Rust file: `{ template, line }`. */
export function sentences(text) {
  const source = text.replace(/\r\n/g, "\n"); // a Windows checkout may write CRLF
  const described = describedRanges(source);
  const found = [];
  for (const literal of literals(source)) {
    const inDescription = described.some(([a, b]) => literal.at >= a && literal.at < b);
    if (!inDescription && !CONTEXTS.some((c) => c.test(literal.before))) continue;
    const formatted = /(?:format!|write!|writeln!)\(\s*(?:[\w.]+,\s*)?$|#\[error\(\s*$/.test(literal.before);
    const made = template(literal.text, formatted);
    if (made) found.push({ template: made, line: source.slice(0, literal.at).split("\n").length });
  }
  return found;
}
