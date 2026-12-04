// Recognises a sentence the backend said, so the interface can write it in the person's language (ADR-0088). The backend writes
// English; the table in backend.en.ts, generated from its sources, says how each sentence is made.
import { backend } from "./backend.en.ts";

export type BackendKey = keyof typeof backend;

/** A recognised sentence: its key, and the values it holds. */
export interface Said {
  key: BackendKey;
  args: Record<string, string>;
}

interface Pattern {
  key: BackendKey;
  regex: RegExp;
  names: string[];
  prefix: string;
  literal: number;
}

const escape = (text: string) => text.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

function compile(key: BackendKey, template: string): Pattern {
  const pieces = template.split(/\{([A-Za-z_]\w*)\}/g);
  const names: string[] = [];
  let source = "";
  let literal = 0;
  pieces.forEach((piece, i) => {
    if (i % 2 === 0) {
      source += escape(piece);
      literal += piece.length;
    } else {
      names.push(piece);
      source += "([\\s\\S]*?)";
    }
  });
  return { key, regex: new RegExp(`^${source}$`), names, prefix: pieces[0], literal };
}

let patterns: Pattern[] | null = null;

/** The patterns with the most words of their own first, so the most particular sentence wins. */
function all(): Pattern[] {
  patterns ??= (Object.entries(backend) as [BackendKey, string][])
    .map(([key, template]) => compile(key, template))
    .sort((a, b) => b.literal - a.literal || a.names.length - b.names.length || (a.key < b.key ? -1 : 1));
  return patterns;
}

/** What sentence of the backend this is, or null when it is not one (a name, what a library said, what a model wrote). */
export function recognize(sentence: string): Said | null {
  for (const pattern of all()) {
    if (pattern.prefix && !sentence.startsWith(pattern.prefix)) continue;
    const found = pattern.regex.exec(sentence);
    if (!found) continue;
    return { key: pattern.key, args: Object.fromEntries(pattern.names.map((name, i) => [name, found[i + 1]])) };
  }
  return null;
}
