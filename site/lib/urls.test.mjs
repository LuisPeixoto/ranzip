import assert from "node:assert/strict";
import { test } from "node:test";
import { href, resolveLink, rootPrefix } from "./urls.mjs";

test("a page reaches the root of the site with as many ../ as it is deep", () => {
  assert.equal(rootPrefix(""), "./");
  assert.equal(rootPrefix("pt-br/"), "../");
  assert.equal(rootPrefix("pt-br/docs/work/"), "../../../");
  assert.equal(href("docs/work/", "assets/a.css"), "../../assets/a.css");
  assert.equal(href("", ""), "./");
  assert.equal(href("es/", ""), "../");
});

test("a relative link resolves to a site path, and a link out of the site to nothing", () => {
  assert.deepEqual(resolveLink("docs/work/", "../agents/#levels"), { path: "docs/agents/", hash: "levels" });
  assert.deepEqual(resolveLink("", "assets/a.css"), { path: "assets/a.css", hash: "" });
  assert.deepEqual(resolveLink("docs/work/", "#plan"), { path: "docs/work/", hash: "plan" });
  assert.deepEqual(resolveLink("a/", "../"), { path: "", hash: "" });
  assert.equal(resolveLink("a/", "../../x/"), null);
  assert.equal(resolveLink("a/", "https://example.com/x"), null);
  assert.equal(resolveLink("a/", "//example.com/x"), null);
  assert.equal(resolveLink("a/", "mailto:x@y.z"), null);
  assert.deepEqual(resolveLink("a/", "b.html?v=1#c"), { path: "a/b.html", hash: "c" });
});
