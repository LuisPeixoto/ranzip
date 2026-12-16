import assert from "node:assert/strict";
import { test } from "node:test";
import { keysOf, render } from "./template.mjs";

test("values are escaped, triple braces are not", () => {
  assert.equal(render("{{a}} {{{a}}}", [{ a: "<b>&\"" }]), "&lt;b&gt;&amp;&quot; <b>&\"");
});

test("tilde text keeps its tags out and lets `code` and *emphasis* through", () => {
  assert.equal(render("{{~a}}", [{ a: "Use `--local-only` and *stay* <b>home</b> & \"safe\"" }]), "Use <code>--local-only</code> and <em>stay</em> &lt;b&gt;home&lt;/b&gt; &amp; &quot;safe&quot;");
  assert.equal(render("{{~a}}", [{ a: "2 * 3 = 6" }]), "2 * 3 = 6");
});

test("each repeats its body with the item first and the outer scopes behind it", () => {
  assert.equal(render("{{#each xs}}{{@index}}:{{n}}/{{site}} {{/each}}", [{ xs: [{ n: "a" }, { n: "b" }], site: "S" }]), "1:a/S 2:b/S ");
  assert.equal(render("{{#each xs}}[{{this}}]{{/each}}", [{ xs: ["p", "q"] }]), "[p][q]");
});

test("loops and conditions nest", () => {
  const t = "{{#each rows}}{{#if on}}<{{#each cells}}{{this}}{{/each}}>{{/if}}{{/each}}";
  assert.equal(render(t, [{ rows: [{ on: true, cells: ["a", "b"] }, { on: false, cells: ["c"] }, { on: true, cells: ["d"] }] }]), "<ab><d>");
});

test("if is false for a missing, empty, false or zero value, and true otherwise", () => {
  for (const v of [undefined, null, "", false, 0, []]) assert.equal(render("{{#if v}}yes{{/if}}", [{ v }]), "");
  for (const v of ["x", true, 1, ["a"], { a: 1 }]) assert.equal(render("{{#if v}}yes{{/if}}", [{ v }]), "yes");
});

test("a name that is not found, a loop over a non-list and an unclosed block are errors", () => {
  assert.throws(() => render("{{nope}}", [{}]), /missing value for \{\{nope\}\}/);
  assert.throws(() => render("{{#each x}}a{{/each}}", [{ x: "s" }]), /needs a list/);
  assert.throws(() => render("{{#each x}}a", [{ x: [] }]), /never closed/);
  assert.throws(() => render("{{#if x}}a{{/each}}", [{ x: 1 }]), /closes/);
});

test("what a value holds is never read as a template", () => {
  const value = "{{nope}} {{#each x}} {{{y}}} {{/if}}";
  assert.equal(render("{{{a}}}|{{a}}|{{#each xs}}{{{this}}}{{/each}}", [{ a: value, xs: [value] }]), `${value}|${value}|${value}`);
});

test("keysOf lists every path, and a list through its first item", () => {
  assert.deepEqual(keysOf({ a: { b: 1 }, c: [{ d: 1 }, { e: 2 }], f: [] }), ["a.b", "c[]", "c[].d", "f[]"]);
});
