import assert from "node:assert/strict";
import { test } from "node:test";
import { minifyCss, minifyHtml, minifyJs } from "./minify.mjs";

test("css loses comments and spaces", () => {
  assert.equal(minifyCss("/* c */ a { color: red; margin: 0 auto; }\n b > i { x: y; }"), "a{color:red;margin:0 auto}b>i{x:y}");
});

test("js keeps strings, templates and regular expressions, and does not fuse words", () => {
  const out = minifyJs('// c\nconst a = "x // y"; let b = /a\\/b[/]/g.test(a); return b ? 1 : 2; /* z */ const t = `a b`;');
  assert.equal(out, 'const a="x // y";let b=/a\\/b[/]/g.test(a);return b?1:2;const t=`a b`;');
  assert.equal(new Function(minifyJs("var q = 1 + +2; var r = q - -1; return [q, r];"))().join(), "3,4");
});

test("html keeps pre and script as they are", () => {
  const out = minifyHtml("<!-- c --><div>\n  <p>a   b</p>\n</div><pre>x\n   y</pre><script>\n var a = 1;\n</script>");
  assert.equal(out, "<div> <p>a b</p> </div><pre>x\n   y</pre><script>\n var a = 1;\n</script>");
});
