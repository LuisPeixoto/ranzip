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

/** The first {{#each}} or {{#if}} with the tag that closes it, counting the blocks inside. */
function outermostBlock(text) {
  const tokens = /\{\{#(each|if) ([\w.@]+)\}\}|\{\{\/(each|if)\}\}/g;
  const stack = [];
  let first = null;
  let t;
  while ((t = tokens.exec(text))) {
    if (t[1]) {
      stack.push(t[1]);
      if (!first) first = { kind: t[1], path: t[2], start: t.index, bodyStart: t.index + t[0].length };
    } else {
      const open = stack.pop();
      if (open !== t[3]) throw new Error(`{{/${t[3]}}} closes {{#${open ?? "nothing"}}}`);
      if (!stack.length) return { ...first, end: t.index + t[0].length, body: text.slice(first.bodyStart, t.index) };
    }
  }
  if (first) throw new Error(`{{#${first.kind} ${first.path}}} is never closed`);
  return null;
}

/** Escaped text with `code` and *emphasis* turned into the two tags the pages allow. */
const inline = (text) =>
  escapeHtml(text)
    .replace(/`([^`]+)`/g, "<code>$1</code>")
    .replace(/\*([^*]+)\*/g, "<em>$1</em>");

export function render(template, scopes) {
  let out = template;
  for (;;) {
    const block = outermostBlock(out);
    if (!block) break;
    let body = "";
    if (block.kind === "if") {
      if (truthy(find(scopes, block.path))) body = render(block.body, scopes);
    } else {
      const list = lookup(scopes, block.path);
      if (!Array.isArray(list)) throw new Error(`{{#each ${block.path}}} needs a list`);
      body = list
        .map((item, i) => {
          const scope = item && typeof item === "object" ? { ...item, "@index": i + 1 } : { this: item, "@index": i + 1 };
          return render(block.body, [scope, ...scopes]);
        })
        .join("");
    }
    out = out.slice(0, block.start) + body + out.slice(block.end);
  }
  return out
    .replace(/\{\{~([\w.@]+)\}\}/g, (_, p) => inline(String(lookup(scopes, p))))
    .replace(/\{\{\{([\w.@]+)\}\}\}/g, (_, p) => String(lookup(scopes, p)))
    .replace(/\{\{([\w.@]+)\}\}/g, (_, p) => escapeHtml(lookup(scopes, p)));
}

/** Every dotted path of a JSON value, lists as `list[]` with the paths of their first item. */
export function keysOf(value, prefix = "") {
  if (Array.isArray(value)) return [prefix + "[]", ...(value.length ? keysOf(value[0], prefix + "[]") : [])];
  if (value && typeof value === "object") return Object.entries(value).flatMap(([k, v]) => keysOf(v, prefix ? `${prefix}.${k}` : k));
  return [prefix];
}
