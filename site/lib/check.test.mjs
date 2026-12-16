// The check has to be able to fail: each test builds a small site, breaks one thing on purpose and expects the check to say so.

import assert from "node:assert/strict";
import { copyFileSync, mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { dirname } from "node:path";
import { after, test } from "node:test";
import { fileURLToPath } from "node:url";
import { buildSite } from "./build.mjs";
import { checkSite } from "./check.mjs";

const TITLE = "A harness for AI agents you control, run locally";
const DESCRIPTION = "A local-first platform for AI agents: you decide what a model may see and do, and when a person has to say yes, always.";
const made = [];

const page = (body = "", extraHead = "") => `<!doctype html><html lang="{{page.lang}}"><head><meta charset="utf-8"><title>{{meta.title}}</title>
<meta name="description" content="{{meta.description}}"><link rel="canonical" href="{{page.canonical}}">{{{page.alternates}}}${extraHead}
<link rel="stylesheet" href="{{page.root}}{{page.css}}"></head><body><h1 id="top">{{hero}}</h1>${body}<script src="{{page.root}}{{page.js}}" defer></script></body></html>`;

/** Builds a fixture site and returns what check needs. `o` changes the files before the build. */
async function fixture(o = {}) {
  const dir = mkdtempSync(join(tmpdir(), "ranzip-site-"));
  made.push(dir);
  const root = join(dir, "site");
  for (const d of ["i18n", "assets", "static"]) mkdirSync(join(root, d), { recursive: true });
  const locales = o.locales ?? [
    { code: "en", path: "", lang: "en", hreflang: "en", label: "English", og: "en_US" },
    { code: "pt-BR", path: "pt-br/", lang: "pt-BR", hreflang: "pt-BR", label: "Português", og: "pt_BR" },
  ];
  writeFileSync(join(dir, "Cargo.toml"), '[workspace.package]\nversion = "1.2.3"\n');
  writeFileSync(join(root, "site.json"), JSON.stringify({ url: "https://example.test", name: "Ex", locales }));
  writeFileSync(join(root, "template.html"), o.template ?? page());
  writeFileSync(join(root, "404.html"), "<!doctype html><title>x</title><h1>x</h1>");
  writeFileSync(join(root, "assets", "styles.css"), "a{color:red}");
  writeFileSync(join(root, "assets", "main.js"), "var a = 1;");
  if (o.pictures) {
    mkdirSync(join(root, "assets", "img"), { recursive: true });
    const real = join(dirname(fileURLToPath(import.meta.url)), "../assets/img");
    for (const w of [800, 1600]) copyFileSync(join(real, `work-plan-${w}.webp`), join(root, "assets", "img", `shot-${w}.webp`));
  }
  writeFileSync(join(root, "static", "CNAME"), o.cname ?? "example.test\n");
  writeFileSync(join(root, "static", "robots.txt"), o.robots ?? "Sitemap: https://example.test/sitemap.xml\n");
  writeFileSync(join(root, "static", ".nojekyll"), "");
  for (const l of locales) {
    const strings = o.strings?.[l.code] ?? { meta: { title: TITLE + (l.code === "en" ? "" : " (pt)"), description: DESCRIPTION + (l.code === "en" ? "" : " (pt)") }, hero: "Hello" };
    writeFileSync(join(root, "i18n", `${l.code}.json`), JSON.stringify(strings));
  }
  const dist = join(dir, "dist");
  const built = await buildSite({ root, repoRoot: dir, dist });
  return { dist, ...built };
}

after(() => made.forEach((d) => rmSync(d, { recursive: true, force: true })));

test("a sound site passes, and says the version of Cargo.toml", async () => {
  const f = await fixture();
  assert.deepEqual(checkSite(f), []);
  assert.equal(f.site.version, "1.2.3");
  assert.equal(f.pages.length, 2);
  assert.match(f.pages[1].html, /<link rel="canonical" href="https:\/\/example\.test\/pt-br\/">/);
  assert.match(f.pages[1].html, /href="\.\.\/assets\/styles\.[0-9a-f]{10}\.css"/);
});

test("a language that lacks a key, or has an extra one, fails", async () => {
  const en = { meta: { title: TITLE, description: DESCRIPTION }, hero: "Hello", more: "x" };
  const pt = { meta: { title: TITLE + " (pt)", description: DESCRIPTION + " (pt)" }, hero: "Olá", extra: "y" };
  const problems = checkSite(await fixture({ strings: { en, "pt-BR": pt } }));
  assert.ok(problems.some((p) => p === "pt-BR: missing more"), problems.join("\n"));
  assert.ok(problems.some((p) => p === "pt-BR: extra extra"), problems.join("\n"));
});

test("a link to a page that was not built, to a missing #section and to an absolute path fail", async () => {
  const body = '<a href="{{page.root}}nope/">a</a><a href="#nowhere">b</a><a href="/assets/x.css">c</a><a href="{{page.root}}pt-br/#ghost">d</a><a href="{{page.root}}pt-br/#top">ok</a>';
  const problems = checkSite(await fixture({ template: page(body) }));
  assert.ok(problems.some((p) => /leads to nope\/, which was not built/.test(p)), problems.join("\n"));
  assert.ok(problems.some((p) => /link to #nowhere|link #nowhere has no target|#nowhere/.test(p)), problems.join("\n"));
  assert.ok(problems.some((p) => /absolute link \/assets\/x\.css/.test(p)), problems.join("\n"));
  assert.ok(problems.some((p) => /has no target #ghost/.test(p)), problems.join("\n"));
  assert.ok(!problems.some((p) => /#top/.test(p)), "a link to an existing id is fine");
});

test("an image without alt or size, a link without href, an inline style and a leftover .md link fail", async () => {
  const body = '<img src="{{page.root}}{{page.css}}"><a name="x">n</a><p style="color:red">s</p><a href="docs.md#a">m</a>';
  const problems = checkSite(await fixture({ template: page(body) }));
  for (const re of [/an <img> has no alt/, /an <img> has no width/, /an <a> has no href/, /inline style/, /points at a Markdown file/]) assert.ok(problems.some((p) => re.test(p)), `${re}\n${problems.join("\n")}`);
});

test("a title or a description that is too short or the same on two pages fails", async () => {
  const same = { meta: { title: "Short", description: "Short too" }, hero: "Hello" };
  const problems = checkSite(await fixture({ strings: { en: same, "pt-BR": same } }));
  assert.ok(problems.some((p) => /title is 5 wide/.test(p)), problems.join("\n"));
  assert.ok(problems.some((p) => /description is 9 wide/.test(p)), problems.join("\n"));
  assert.ok(problems.some((p) => /title is the same as/.test(p)), problems.join("\n"));
});

test("a page with two h1, a missing canonical and a target=_blank without noopener fail", async () => {
  const body = '<h1>again</h1><a href="https://e.test" target="_blank">x</a>';
  const template = page(body).replace('<link rel="canonical" href="{{page.canonical}}">', "");
  const problems = checkSite(await fixture({ template }));
  for (const re of [/needs exactly one h1, has 2/, /canonical is missing/, /without rel="noopener"/]) assert.ok(problems.some((p) => re.test(p)), `${re}\n${problems.join("\n")}`);
});

test("a robots.txt without the sitemap and a CNAME that disagrees with the address fail", async () => {
  const problems = checkSite(await fixture({ robots: "User-agent: *\n", cname: "other.test\n" }));
  assert.ok(problems.some((p) => /robots\.txt does not point to the sitemap/.test(p)), problems.join("\n"));
  assert.ok(problems.some((p) => /CNAME says other\.test/.test(p)), problems.join("\n"));
});

test("a placeholder left in the text fails, and a name the strings lack stops the build", async () => {
  await assert.rejects(fixture({ template: page("{{nope}}") }), /missing value for \{\{nope\}\}/);
  const left = { meta: { title: TITLE, description: DESCRIPTION }, hero: "Hello {{oops}}" };
  const problems = checkSite(await fixture({ locales: [{ code: "en", path: "", lang: "en", hreflang: "en", label: "English", og: "en_US" }], strings: { en: left } }));
  assert.ok(problems.some((p) => /an unresolved placeholder is left/.test(p)), problems.join("\n"));
});

test("a picture offered at two widths reaches each page with relative links and its real size", async () => {
  const body = '<img src="{{img.shot.src}}" srcset="{{img.shot.srcset}}" width="{{img.shot.width}}" height="{{img.shot.height}}" alt="A shot">';
  const f = await fixture({ template: page(body), pictures: true });
  assert.deepEqual(checkSite(f), []);
  const home = f.pages[0].html;
  const sub = f.pages[1].html;
  assert.match(home, /<img src="\.\/assets\/img\/shot-1600\.[0-9a-f]{10}\.webp" srcset="\.\/assets\/img\/shot-800\.[0-9a-f]{10}\.webp 800w, \.\/assets\/img\/shot-1600\.[0-9a-f]{10}\.webp 1600w" width="1600" height="1000"/);
  assert.match(sub, /<img src="\.\.\/assets\/img\/shot-1600\./);
});
