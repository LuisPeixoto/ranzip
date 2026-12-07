// Finds the text a person reads that is written in the code instead of the catalogue (ADR-0040). Used by tools/check-text.mjs.
//
// In a .svelte file: text between tags, and the values of the attributes that name something a person reads (aria-label, title,
// placeholder, label, hint ...), as plain text or as a string inside an expression. In a .ts file and in a script: string and template
// literals that read as prose. A literal is prose when it has two words, or one word that starts with a capital: "Save", "Not found",
// `${n} tasks`. Identifiers, class names, paths, urls and keyboard glyphs are not.
import { createRequire } from "node:module";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { DOM_QUERIES, isCode } from "./code-text.mjs";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "../..");
const require = createRequire(join(root, "apps/desktop/package.json"));
const { parse } = require("svelte/compiler");
const ts = require("typescript");

/** Attributes whose text a person reads. */
export const READ_ATTRIBUTES = new Set([
  "aria-label", "aria-description", "aria-placeholder", "aria-roledescription", "aria-valuetext", "title", "placeholder", "alt", "label",
  "hint", "description", "subtitle", "text", "tooltip", "caption", "heading", "message", "help", "legend", "summary", "empty", "emptyText",
  "confirm", "cancel", "submit", "unit", "suffix", "prefix", "badge", "note", "detail", "error",
]);

/** Attributes whose strings are code to the browser or to the component: their words are never read. */
const CODE_ATTRIBUTES = new Set([
  "class", "style", "d", "viewBox", "points", "transform", "stroke", "fill", "href", "src", "type", "accept", "rel", "target", "autocomplete",
  "inputmode", "pattern", "role", "id", "for", "name", "slot", "key", "xmlns",
]);

/** Two words side by side: whatever attribute carries them, a person is likely to read them. */
const SENTENCE = /\p{L}{2,}\s+\p{L}{2,}/u;

/** Elements whose text is a code, a key of the keyboard or a name that stays as it is. */
const VERBATIM = new Set(["script", "style", "code", "pre", "kbd", "title", "Kbd"]);

const LETTERS = /\p{L}{2,}/u;

/** The product's name, written the same in every language. Alone it needs no translation; inside a sentence the sentence does. */
const PRODUCT = "Ranzip";

/** Does this string read as something a person reads? */
export function isProse(text) {
  const t = text.trim();
  if (!LETTERS.test(t) || isCode(t) || t === PRODUCT) return false;
  if (/^(https?:|\/|\.\/|#|--|[a-z]+:\/\/)/.test(t)) return false; // an address, a path, a token
  if (/^[\w.\-:/@%$#{}()[\]<>=+*,;|&^!~?'"` ]*$/.test(t) && !/\s/.test(t) && !/^[A-Z]/.test(t)) return false; // one lower-case word: an identifier
  if (!/\s/.test(t) && /^[a-z0-9_.\-/:]+$/i.test(t) && !/^[A-Z][a-z]/.test(t)) return false; // snake, kebab, dotted, upper-case constants
  if (/^[A-Z0-9_]+$/.test(t)) return false;
  if (/^[a-z]+([A-Z][a-z]+)+$/.test(t)) return false; // camelCase
  return true;
}

/** A word, however short a sentence: what is written between tags is read, even when it is a single lower-case word. */
const WORD = /(^|\s)\p{Ll}{3,}($|[\s.,:;!?…])/u;

/** The properties that name something a person reads, in a list of items handed to a component (`{ key: "Model", value }`). */
const READ_PROPERTIES = new Set(["key", "label", "title", "detail", "hint", "description", "text"]);

/** The strings an expression between tags would put on the screen: its branches and joins, not what it passes to functions. */
function rendered(node, out = []) {
  if (!node) return out;
  if (node.type === "Literal" && typeof node.value === "string") out.push({ start: node.start, text: node.value });
  else if (node.type === "TemplateLiteral") {
    for (const q of node.quasis) out.push({ start: q.start, text: q.value.cooked ?? q.value.raw });
    for (const e of node.expressions) rendered(e, out);
  } else if (node.type === "ConditionalExpression") {
    rendered(node.consequent, out);
    rendered(node.alternate, out);
  } else if (node.type === "LogicalExpression" || (node.type === "BinaryExpression" && node.operator === "+")) {
    rendered(node.left, out);
    rendered(node.right, out);
  }
  return out;
}

const lineOf = (source, index) => source.slice(0, index).split("\n").length;

function walk(node, visit, parents = []) {
  if (!node || typeof node !== "object") return;
  if (Array.isArray(node)) {
    for (const child of node) walk(child, visit, parents);
    return;
  }
  if (typeof node.type === "string") {
    visit(node, parents);
    parents = [...parents, node];
  }
  for (const key of Object.keys(node)) {
    if (key === "parent" || key === "metadata") continue;
    walk(node[key], visit, parents);
  }
}

/** `"task" : "tasks"`: a plural chosen by hand, which no other language makes this way. */
const pluralPair = (a, b) => typeof a === "string" && typeof b === "string" && /^\p{Ll}{3,}$/u.test(a) && (b === `${a}s` || b === `${a}es`);

/** A little word between two values (`${done} of ${total}`), which makes a sentence of them. */
const JOINER = /^ (?:of|in|to|by|and|\p{Ll}{3,}) $/u;

/** A word before a value (`today ${time}`), which a translation may need after it. */
const LEADER = /^\p{Ll}{3,} $/u;

/** String literals inside a JS expression (as acorn/estree nodes) that read as prose, skipping comparison operands. */
function proseInExpression(expression, offset = 0) {
  const found = [];
  walk(expression, (node, parents) => {
    const parent = parents[parents.length - 1];
    if (node.type === "ConditionalExpression" && pluralPair(node.consequent?.value, node.alternate?.value)) {
      found.push({ start: node.start + offset, end: node.end + offset, text: `${node.consequent.value} / ${node.alternate.value}` });
    }
    if (node.type === "TemplateElement" && (JOINER.test(node.value.cooked ?? "") || (node.tail === false && parent?.quasis?.[0] === node && LEADER.test(node.value.cooked ?? "")))) {
      found.push({ start: node.start + offset, end: node.end + offset, text: node.value.cooked });
    }
    const inComparison = parent?.type === "BinaryExpression" && ["===", "!==", "==", "!=", "in"].includes(parent.operator);
    const isKey = parent?.type === "Property" && parent.key === node && !parent.computed;
    const isTest = parent?.type === "SwitchCase" && parent.test === node;
    if (parents.some((p) => p.type === "CallExpression" && DOM_QUERIES.has(p.callee?.property?.name ?? p.callee?.name))) return;
    if (node.type === "Literal" && typeof node.value === "string" && !inComparison && !isKey && !isTest && isProse(node.value)) {
      found.push({ start: node.start + offset, end: node.end + offset, text: node.value });
    }
    const cooked = node.type === "TemplateElement" ? (node.value.cooked ?? node.value.raw) : "";
    if (node.type === "TemplateElement" && !inComparison && (isProse(cooked) || (/^ \p{Ll}{3,}$/u.test(cooked) && !isCode(cooked)))) {
      found.push({ start: node.start + offset, end: node.end + offset, text: node.value.cooked ?? node.value.raw });
    }
  });
  return found;
}

/** Findings in a .svelte file: `{ line, kind, text }`. */
export function scanSvelte(source) {
  const ast = parse(source, { modern: true });
  const out = [];
  const push = (kind, start, text) => out.push({ line: lineOf(source, start), kind, text: text.replace(/\s+/g, " ").trim() });
  walk(ast.fragment, (node, parents) => {
    const names = parents.filter((p) => p.type === "RegularElement" || p.type === "SvelteElement" || p.type === "Component").map((p) => p.name);
    const inAttribute = parents.some((p) => p.type === "Attribute" || p.type === "SpreadAttribute" || /Directive$/.test(p.type));
    if (node.type === "Text" && !inAttribute) {
      if (names.some((n) => VERBATIM.has(n))) return;
      if (isProse(node.data) || WORD.test(node.data)) push("text", node.start, node.data);
    }
    if (node.type === "ExpressionTag" && !inAttribute) {
      const found = new Map(proseInExpression(node.expression).map((f) => [f.start, f.text]));
      for (const f of rendered(node.expression)) if (WORD.test(f.text)) found.set(f.start, f.text);
      for (const [start, text] of found) push("text in an expression", start, text);
    }
    // A list of items handed to a component carries its words in properties.
    if (node.type === "Attribute" && node.value !== true && !/^on[a-z]+$/.test(node.name) && !READ_ATTRIBUTES.has(node.name)) {
      for (const part of Array.isArray(node.value) ? node.value : [node.value]) {
        if (part.type !== "ExpressionTag") continue;
        walk(part.expression, (inner) => {
          if (inner.type !== "Property" || !READ_PROPERTIES.has(inner.key?.name)) return;
          const v = inner.value;
          if (v?.type === "Literal" && typeof v.value === "string" && /^\p{Lu}\p{Ll}/u.test(v.value)) push(`property ${inner.key.name}`, v.start, v.value);
          // A label built around a value (`All ${n}`) holds words too.
          if (v?.type === "TemplateLiteral" && v.quasis.some((q) => /(^|\s)\p{L}{2,}($|\s|:)/u.test(q.value.cooked ?? ""))) {
            push(`property ${inner.key.name}`, v.start, v.quasis.map((q) => q.value.cooked).join("{}"));
          }
        });
      }
    }
    // A sentence handed to a component in any other attribute (an item of a list, a detail) is read as well.
    if (node.type === "Attribute" && node.value !== true && !/^on[a-z]+$/.test(node.name) && !READ_ATTRIBUTES.has(node.name) && !CODE_ATTRIBUTES.has(node.name) && !node.name.startsWith("data-")) {
      for (const part of Array.isArray(node.value) ? node.value : [node.value]) {
        if (part.type !== "ExpressionTag") continue;
        for (const f of proseInExpression(part.expression)) if (SENTENCE.test(f.text)) push(`inside ${node.name}`, f.start, f.text);
      }
    }
    // A tooltip handed to an action is read as well.
    if (node.type === "UseDirective" && node.name === "tooltip" && node.expression) for (const f of proseInExpression(node.expression)) push("tooltip", f.start, f.text);
    // What an event handler or a directive does with a sentence (a toast, a confirmation) is read by a person too.
    if (node.type === "Attribute" && /^on[a-z]+$/.test(node.name) && node.value !== true) {
      for (const part of Array.isArray(node.value) ? node.value : [node.value]) {
        if (part.type === "ExpressionTag") for (const f of proseInExpression(part.expression)) push(`handler ${node.name}`, f.start, f.text);
      }
    }
    if (node.type === "Attribute" && READ_ATTRIBUTES.has(node.name)) {
      const parts = node.value === true ? [] : Array.isArray(node.value) ? node.value : [node.value];
      for (const part of parts) {
        if (part.type === "Text" && isProse(part.data)) push(`attribute ${node.name}`, part.start, part.data);
        if (part.type === "ExpressionTag") {
          for (const f of proseInExpression(part.expression)) push(`attribute ${node.name}`, f.start, f.text);
        }
      }
    }
  });
  for (const script of [ast.instance, ast.module]) {
    if (!script) continue;
    for (const f of proseInExpression(script.content)) push("script", f.start, f.text);
    // A table of labels in a script holds words even when each is one lower-case word.
    walk(script.content, (node) => {
      if (node.type !== "VariableDeclarator" || !/label|word|wording/i.test(node.id?.name ?? "") || node.init?.type !== "ObjectExpression") return;
      for (const property of node.init.properties) {
        const v = property.value;
        if (v?.type === "Literal" && typeof v.value === "string" && /^\p{Ll}{3,}$/u.test(v.value)) push("label", v.start, v.value);
      }
    });
  }
  return out;
}

/** Findings in a .ts file. */
export function scanTs(source) {
  const file = ts.createSourceFile("x.ts", source, ts.ScriptTarget.ES2022, true);
  const out = [];
  const push = (node, text) => out.push({ line: file.getLineAndCharacterOfPosition(node.getStart()).line + 1, kind: "string", text: text.replace(/\s+/g, " ").trim() });
  const inDomQuery = (node) => {
    for (let at = node.parent; at; at = at.parent) {
      if (!ts.isCallExpression(at)) continue;
      const callee = ts.isPropertyAccessExpression(at.expression) ? at.expression.name.getText() : at.expression.getText();
      if (DOM_QUERIES.has(callee)) return true;
    }
    return false;
  };
  const visit = (node) => {
    const parent = node.parent;
    const skip =
      !parent ||
      ts.isImportDeclaration(parent) ||
      ts.isExportDeclaration(parent) ||
      ts.isLiteralTypeNode(parent) ||
      ts.isPropertyAssignment(parent) && parent.name === node ||
      ts.isPropertySignature(parent) ||
      ts.isCaseClause(parent) ||
      ts.isEnumMember(parent) ||
      ts.isImportTypeNode(parent) ||
      ts.isModuleDeclaration(parent) ||
      (ts.isBinaryExpression(parent) && [ts.SyntaxKind.EqualsEqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsEqualsToken, ts.SyntaxKind.EqualsEqualsToken, ts.SyntaxKind.ExclamationEqualsToken].includes(parent.operatorToken.kind)) ||
      (ts.isCallExpression(parent) && ts.isPropertyAccessExpression(parent.expression) && parent.expression.expression.getText() === "console") ||
      inDomQuery(node);
    if (ts.isConditionalExpression(node) && ts.isStringLiteral(node.whenTrue) && ts.isStringLiteral(node.whenFalse) && pluralPair(node.whenTrue.text, node.whenFalse.text)) {
      push(node, `${node.whenTrue.text} / ${node.whenFalse.text}`);
    }
    if (ts.isTemplateExpression(node) && !inDomQuery(node) && (LEADER.test(node.head.text) || node.templateSpans.some((s) => JOINER.test(s.literal.text)))) {
      push(node, [node.head.text, ...node.templateSpans.map((s) => s.literal.text)].join("{}"));
    }
    if (ts.isVariableDeclaration(node) && /label|word|wording/i.test(node.name.getText()) && node.initializer && ts.isObjectLiteralExpression(node.initializer)) {
      for (const property of node.initializer.properties) {
        const v = ts.isPropertyAssignment(property) ? property.initializer : null;
        if (v && ts.isStringLiteral(v) && /^\p{Ll}{3,}$/u.test(v.text)) push(v, v.text);
      }
    }
    if ((ts.isStringLiteral(node) || ts.isNoSubstitutionTemplateLiteral(node)) && !skip) {
      if (isProse(node.text)) push(node, node.text);
    } else if (ts.isTemplateExpression(node) && !skip) {
      const parts = [node.head.text, ...node.templateSpans.map((s) => s.literal.text)];
      // A word set off from a value by a space (`${n} step`) is part of a sentence too.
      if (parts.some((p) => isProse(p) || /\p{L}{3,}.*\s+\p{L}{2,}/u.test(p) || /^ \p{Ll}{3,}$/u.test(p))) push(node, parts.join("{}"));
    }
    ts.forEachChild(node, visit);
  };
  visit(file);
  return out;
}
