import assert from "node:assert/strict";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { cut, describe, docsConfig, rewriteLink, searchIndex, sectionsOf, weight } from "./docs.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const slugs = new Set(["work", "agents"]);
const ctx = (from = "docs/work/", localePrefix = "") => ({ from, localePrefix, slugs, repo: "https://github.com/o/r" });

test("a link to another guide goes to its page, from any depth, with its anchor", () => {
  assert.equal(rewriteLink("agents.md", ctx()), "../../docs/agents/");
  assert.equal(rewriteLink("agents.md#teams", ctx()), "../../docs/agents/#teams");
  assert.equal(rewriteLink("agents.md", ctx("pt-br/docs/work/", "pt-br/")), "../../../pt-br/docs/agents/");
});

test("a link to a file outside the guides goes to the file on GitHub, a folder to its tree", () => {
  assert.equal(rewriteLink("adr/0105-x.md", ctx()), "https://github.com/o/r/blob/main/docs/adr/0105-x.md");
  assert.equal(rewriteLink("../crates/ranzip-core/src/plan.rs", ctx()), "https://github.com/o/r/blob/main/crates/ranzip-core/src/plan.rs");
  assert.equal(rewriteLink("../CHANGELOG.md#unreleased", ctx()), "https://github.com/o/r/blob/main/CHANGELOG.md#unreleased");
  assert.equal(rewriteLink("audits/", ctx()), "https://github.com/o/r/tree/main/docs/audits");
  assert.equal(rewriteLink("../crates", ctx()), "https://github.com/o/r/tree/main/crates");
  assert.equal(rewriteLink("unknown.md", ctx()), "https://github.com/o/r/blob/main/docs/unknown.md", "a guide the site does not list stays a file on GitHub");
});

test("addresses, anchors and mail are left as they are, and a path that leaves the repository is not rewritten", () => {
  for (const l of ["https://example.com/a", "mailto:a@b.c", "#section", "//cdn.example/x"]) assert.equal(rewriteLink(l, ctx()), l);
  assert.equal(rewriteLink("../../../etc/passwd", ctx()), "../../../etc/passwd");
});

test("width counts a CJK character twice, and cut stops at a word with an ellipsis", () => {
  assert.equal(weight("abc"), 3);
  assert.equal(weight("中文"), 4);
  assert.equal(cut("one two three four", 30), "one two three four");
  assert.equal(cut("one two three four", 12), "one two…");
  assert.ok(weight(cut("word ".repeat(80), 165)) <= 165);
});

test("a description joins paragraphs until it is long enough, and never goes past the limit", () => {
  const d = describe(["Short one.", "A second paragraph that adds a good deal of words to the first so it is long enough to use."], "fallback");
  assert.ok(weight(d) >= 40 && weight(d) <= 165);
  assert.ok(d.startsWith("Short one. A second"));
  assert.ok(describe([], "A fallback description that is, on its own, long enough to be used when a guide has no paragraph at all, or one too short.").startsWith("A fallback"));
  assert.ok(weight(describe(["x ".repeat(300)], "f")) <= 165);
});

test("the sections of a guide, for the search, are the text under each h2 and h3", () => {
  const html = '<p>Intro words.</p><h2 id="a">First<a class="h-anchor" href="#a" aria-label="First">#</a></h2><p>Alpha &amp; beta.</p><h3 id="b">Second</h3><p>Gamma <code>x &lt; y</code>.</p>';
  assert.deepEqual(sectionsOf(html), [
    { id: "", heading: "", text: "Intro words." },
    { id: "a", heading: "First", text: "Alpha & beta." },
    { id: "b", heading: "Second", text: "Gamma x < y ." },
  ]);
  const index = searchIndex([{ slug: "g", title: "Guide", html }]);
  assert.deepEqual(index[1], { p: "g", t: "Guide", h: "First", a: "a", x: "Alpha & beta." });
});

test("docs.json must list every guide of docs/ once, and nothing that is not there", () => {
  const real = docsConfig(join(here, ".."), join(here, "../.."));
  assert.deepEqual(real.problems, []);
  assert.ok(real.entries.length >= 39);

  const dir = mkdtempSync(join(tmpdir(), "ranzip-docs-"));
  try {
    mkdirSync(join(dir, "site"));
    mkdirSync(join(dir, "docs"));
    for (const f of ["a.md", "b.md"]) writeFileSync(join(dir, "docs", f), "# x");
    writeFileSync(join(dir, "site/docs.json"), JSON.stringify({ sections: [{ id: "s", pages: ["a", "a", "ghost"] }] }));
    const { problems } = docsConfig(join(dir, "site"), dir);
    assert.ok(problems.includes("docs.json lists a twice"));
    assert.ok(problems.includes("docs.json lists ghost, which is not in docs/"));
    assert.ok(problems.includes("docs/b.md is not in docs.json, so the site would not show it"));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
