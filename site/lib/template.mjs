// A small template engine, enough for the pages of the site and no more.
//   {{path}}  the value, HTML-escaped       {{{path}}}  the value as it is
//   {{~path}}  the value, HTML-escaped, then `code` becomes <code> and *words* become <em>: text a translator can write plainly
//   {{#each path}} … {{/each}}  once per item; inside, names are looked up in the item first, then outward.
//                               {{@index}} is the position from 1 and {{this}} the item itself.
//   {{#if path}} … {{/if}}      only when the value is there (not missing, empty, false or zero)
// A name that is not found is an error, so a typo cannot ship as an empty hole.

export const escapeHtml = (v) =>
  String(v).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");

function find(scopes, path) {
  const parts = path.split(".");
  for (const scope of scopes) {
    let cur = scope;
    for (const p of parts) {
      if (cur == null) break;
      cur = cur[p];
    }
    if (cur !== undefined && cur !== null) return cur;
  }
  return undefined;
}

function lookup(scopes, path) {
  const value = find(scopes, path);
  if (value === undefined) throw new Error(`missing value for {{${path}}}`);
  return value;
}

const truthy = (v) => !(v === undefined || v === null || v === false || v === "" || v === 0 || (Array.isArray(v) && v.length === 0));

/** Escaped text with `code` and *emphasis* turned into the two tags the pages allow. */
const inline = (text) =>
  escapeHtml(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*([^*]+)\*/g, "<em>$1</em>");

const TOKEN = /\{\{\{([\w.@]+)\}\}\}|\{\{~([\w.@]+)\}\}|\{\{#(each|if) ([\w.@]+)\}\}|\{\{\/(each|if)\}\}|\{\{([\w.@]+)\}\}/g;

/** The template as a tree of text, values and blocks. A value is never read again as a template, whatever it holds. */
function parse(template) {
  const root = { children: [] };
  const stack = [root];
  let last = 0;
  const text = (to) => {
    if (to > last) stack.at(-1).children.push({ type: "text", text: template.slice(last, to) });
  };
  TOKEN.lastIndex = 0;
  let t;
  while ((t = TOKEN.exec(template))) {
    text(t.index);
    last = t.index + t[0].length;
    if (t[1]) stack.at(-1).children.push({ type: "raw", path: t[1] });
    else if (t[2]) stack.at(-1).children.push({ type: "inline", path: t[2] });
    else if (t[3]) {
      const node = { type: t[3], path: t[4], children: [] };
      stack.at(-1).children.push(node);
      stack.push(node);
    } else if (t[5]) {
      const open = stack.length > 1 ? stack.pop() : null;
      if (!open || open.type !== t[5]) throw new Error(`{{/${t[5]}}} closes {{#${open?.type ?? "nothing"}}}`);
    } else stack.at(-1).children.push({ type: "escaped", path: t[6] });
  }
  text(template.length);
  if (stack.length > 1) throw new Error(`{{#${stack.at(-1).type} ${stack.at(-1).path}}} is never closed`);
  return root;
}

function evaluate(node, scopes) {
  let out = "";
  for (const n of node.children) {
    switch (n.type) {
      case "text":
        out += n.text;
        break;
      case "raw":
        out += String(lookup(scopes, n.path));
        break;
      case "inline":
        out += inline(String(lookup(scopes, n.path)));
        break;
      case "escaped":
        out += escapeHtml(lookup(scopes, n.path));
        break;
      case "if":
        if (truthy(find(scopes, n.path))) out += evaluate(n, scopes);
        break;
      case "each": {
        const list = lookup(scopes, n.path);
        if (!Array.isArray(list)) throw new Error(`{{#each ${n.path}}} needs a list`);
        list.forEach((item, i) => {
          const scope = item && typeof item === "object" ? { ...item, "@index": i + 1 } : { this: item, "@index": i + 1 };
          out += evaluate(n, [scope, ...scopes]);
        });
        break;
      }
    }
  }
  return out;
}

export function render(template, scopes) {
  return evaluate(parse(template), scopes);
}

/** Every dotted path of a JSON value, lists as `list[]` with the paths of their first item. */
export function keysOf(value, prefix = "") {
  if (Array.isArray(value)) return [prefix + "[]", ...(value.length ? keysOf(value[0], prefix + "[]") : [])];
  if (value && typeof value === "object") return Object.entries(value).flatMap(([k, v]) => keysOf(v, prefix ? `${prefix}.${k}` : k));
  return [prefix];
}
