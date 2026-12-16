// The real site, built into a temporary folder: what the pages promise is checked on the pages themselves.
import assert from "node:assert/strict";
import { cpSync, mkdtempSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { buildSite, cargoVersion } from "./build.mjs";
import { checkSite, markupProblems } from "./check.mjs";
import { buildDocs, docsConfig } from "./docs.mjs";
import { demoFingerprint } from "./demo.mjs";
import { facts } from "./facts.mjs";
import { palette } from "./palette.mjs";

const root = join(dirname(fileURLToPath(import.meta.url)), "..");
const repoRoot = join(root, "..");
const dist = mkdtempSync(join(tmpdir(), "ranzip-real-site-"));
let built;
let landing;
let notFound;

before(async () => {
  const site = JSON.parse(readFileSync(join(root, "site.json"), "utf8"));
  built = await buildSite({ root, repoRoot, dist, palette: palette(repoRoot), facts: facts(repoRoot, site), docs: docsConfig(root, repoRoot).slugs, extra: buildDocs });
  landing = readFileSync(join(dist, "index.html"), "utf8");
  notFound = readFileSync(join(dist, "404.html"), "utf8");
});
after(() => rmSync(dist, { recursive: true, force: true }));

const walk = (dir) => readdirSync(dir).flatMap((n) => (statSync(join(dir, n)).isDirectory() ? walk(join(dir, n)) : [join(dir, n)]));

test("the real site builds with no problem and passes every check", () => {
  assert.deepEqual(built.problems, []);
  assert.deepEqual(checkSite({ dist, ...built }), []);
});

test("the page makes no request to another site: every script, style, font and image is its own", () => {
  const loaded = [...landing.matchAll(/<(?:script|link|img|source)\b[^>]*?\b(?:src|href|srcset)="([^"]+)"/g)].map((m) => m[1]).filter((u) => !/rel="(canonical|alternate)"/.test(u));
  const tags = [...landing.matchAll(/<(?:script|img|source)\b[^>]*\b(?:src|srcset)="([^"]+)"/g), ...landing.matchAll(/<link\b[^>]*rel="(?:stylesheet|preload)"[^>]*href="([^"]+)"/g)].map((m) => m[1]);
  assert.ok(tags.length > 10);
  for (const u of tags) assert.ok(!/^(https?:)?\/\//.test(u), `${u} is not from this site`);
  assert.ok(loaded.length >= tags.length);
});

test("the structured data names the version of Cargo.toml and parses", () => {
  const json = /<script type="application\/ld\+json">(.*?)<\/script>/s.exec(landing)[1];
  const graph = JSON.parse(json)["@graph"];
  const app = graph.find((n) => n["@type"] === "SoftwareApplication");
  assert.equal(app.softwareVersion, cargoVersion(repoRoot));
  assert.equal(app.offers.price, "0");
  assert.ok(graph.some((n) => n["@type"] === "WebSite"));
});

test("the download links are those of the release of this version, for every system", () => {
  const v = cargoVersion(repoRoot);
  for (const name of [`Ranzip_${v}_aarch64.dmg`, `Ranzip_${v}_x64.dmg`, `Ranzip_${v}_x64_en-US.msi`, `Ranzip_${v}_x64-setup.exe`, `Ranzip_${v}_amd64.AppImage`, `Ranzip_${v}_amd64.deb`, `Ranzip-${v}-1.x86_64.rpm`, "SHA256SUMS"]) {
    assert.ok(landing.includes(`/releases/download/v${v}/${name}"`), name);
  }
});

test("the fingerprint of the demo is the one the script computes, and the hero picture is loaded first", () => {
  assert.ok(landing.includes(`data-fp="${demoFingerprint()}"`));
  assert.ok(landing.includes(`${demoFingerprint()}…`));
  assert.match(landing, /<img[^>]*fetchpriority="high"/);
  assert.equal((landing.match(/fetchpriority="high"/g) || []).length, 1);
});

test("every ready-made agent is named, and the numbers on the page are the counted ones", () => {
  for (const name of built.context && facts(repoRoot, built.site).agentNames) assert.ok(landing.includes(`<li class="mono">${name}</li>`), name);
  assert.ok(landing.includes(`<dd>${facts(repoRoot, built.site).guides}</dd>`));
});

test("the page that is not found links from the root, so it works at any depth, and is not indexed", () => {
  assert.match(notFound, /<meta name="robots" content="noindex">/);
  const own = [...notFound.matchAll(/(?:href|src)="([^"#][^"]*)"/g)].map((m) => m[1]).filter((u) => !/^https?:/.test(u));
  assert.ok(own.length > 5);
  for (const u of own) assert.ok(u.startsWith("/"), `${u} would break at /a/b/c`);
});

test("every guide of docs/ has its page, canonical at its own address, with article and breadcrumb data", () => {
  const guides = readdirSync(join(repoRoot, "docs")).filter((n) => n.endsWith(".md")).map((n) => n.slice(0, -3));
  assert.ok(guides.length >= 39);
  for (const slug of guides) {
    const html = readFileSync(join(dist, "docs", slug, "index.html"), "utf8");
    assert.ok(html.includes(`<link rel="canonical" href="https://ranzip.com/docs/${slug}/">`), slug);
    assert.equal((html.match(/<h1\b/g) || []).length, 1, `${slug} has one h1`);
    const types = [...html.matchAll(/"@type":"(TechArticle|BreadcrumbList)"/g)].map((m) => m[1]);
    assert.deepEqual(types.sort(), ["BreadcrumbList", "TechArticle"], slug);
  }
  const sitemap = readFileSync(join(dist, "sitemap.xml"), "utf8");
  for (const slug of guides) assert.equal(sitemap.split(`<loc>https://ranzip.com/docs/${slug}/</loc>`).length - 1, 1, `${slug} is in the sitemap once`);
});

test("the search index has an entry for every guide and stays small enough to load on first use", () => {
  const raw = readFileSync(join(dist, "docs", "search.json"), "utf8");
  const index = JSON.parse(raw);
  assert.ok(index.length > 300);
  assert.ok(Buffer.byteLength(raw) < 400 * 1024, `${Buffer.byteLength(raw)} bytes`);
  const pages = new Set(index.map((e) => e.p));
  for (const slug of ["work", "permissions", "troubleshooting", "getting-started"]) assert.ok(pages.has(slug), slug);
  for (const e of index) assert.ok(e.t && typeof e.x === "string");
});

test("braces shown in a guide stay as text, links to other guides stay on the site, links to the repository go to GitHub", () => {
  const workflows = readFileSync(join(dist, "docs", "workflows", "index.html"), "utf8");
  assert.ok(workflows.includes("<code>{{path}}</code>"));
  const work = readFileSync(join(dist, "docs", "work", "index.html"), "utf8");
  assert.ok(work.includes('href="../../docs/requirements-and-screens/"'));
  assert.ok(work.includes('href="https://github.com/LuisPeixoto/ranzip/blob/main/docs/adr/0092'));
  assert.ok(!/href="[^"]*\.md[#"]/.test(work.replace(/https:\/\/github\.com[^"]*/g, "")), "no link to a .md file is left on the site");
});

test("every page declares its charset in the first 1024 bytes and links the icon, which is the mark of the logo", () => {
  for (const p of built.pages) {
    assert.ok(p.html.indexOf('<meta charset="utf-8">') >= 0 && p.html.indexOf('<meta charset="utf-8">') < 1024, `${p.path}: charset`);
    assert.match(p.html, /<link rel="icon" href="(?:\.\/|(?:\.\.\/)+)favicon\.svg" type="image\/svg\+xml">/, `${p.path}: icon`);
  }
  const icon = readFileSync(join(dist, "favicon.svg"), "utf8");
  assert.equal(icon, readFileSync(join(repoRoot, "design/assets/Logos/ranzip-logo.svg"), "utf8"));
});

test("each language has its landing, in its own language, pointing at the others", () => {
  const roots = { en: "index.html", "pt-BR": "pt-br/index.html", es: "es/index.html", "zh-CN": "zh-cn/index.html" };
  for (const [code, file] of Object.entries(roots)) {
    const html = readFileSync(join(dist, file), "utf8");
    const lang = code === "en" ? "en" : code;
    assert.match(html, new RegExp(`<html[^>]*lang="${lang}"`), code);
    for (const hl of ["en", "pt-BR", "es", "zh-CN", "x-default"]) assert.ok(html.includes(`hreflang="${hl}"`), `${code} lists ${hl}`);
    assert.equal((html.match(/<h1\b/g) || []).length, 1, `${code}: one h1`);
  }
  assert.ok(readFileSync(join(dist, "pt-br/index.html"), "utf8").includes("Agentes que fazem trabalho de verdade"));
  assert.ok(readFileSync(join(dist, "zh-cn/index.html"), "utf8").includes("智能体做真正的工作"));
  const pt = readFileSync(join(dist, "pt-br/index.html"), "utf8");
  assert.ok(pt.includes('href="../es/"') && pt.includes('href="../zh-cn/"') && pt.includes('href="../"'), "the switcher reaches every language with relative links");
});

test("a guide in another language is the English guide, says so, and leaves the indexing to the English page", () => {
  const pt = readFileSync(join(dist, "pt-br/docs/work/index.html"), "utf8");
  const en = readFileSync(join(dist, "docs/work/index.html"), "utf8");
  assert.ok(pt.includes('<link rel="canonical" href="https://ranzip.com/docs/work/">'));
  assert.ok(pt.includes("Ler a página em inglês") && pt.includes('<article lang="en"'));
  assert.ok(!pt.includes('<link rel="alternate"'), "no alternate links between guides that are the same text");
  assert.ok(pt.includes("Documentação do Ranzip"));
  const sitemap = readFileSync(join(dist, "sitemap.xml"), "utf8");
  assert.ok(!sitemap.includes("/pt-br/docs/") && !sitemap.includes("/zh-cn/docs/"), "translated guides are not in the sitemap");
  assert.ok(sitemap.includes("https://ranzip.com/pt-br/</loc>") && sitemap.includes("https://ranzip.com/zh-cn/</loc>"));
  assert.ok(en.includes('<link rel="canonical" href="https://ranzip.com/docs/work/">'));
});

test("a translation that drops a slot, a code span or an emphasis, or is empty, is caught", () => {
  const en = { a: "Use `x` and {fp} for *this*", b: { c: "plain" } };
  assert.deepEqual(markupProblems(en, { a: "Usa `x` y {fp} para *esto*", b: { c: "simple" } }), []);
  assert.equal(markupProblems(en, { a: "Usa x y {fp} para *esto*", b: { c: "simple" } }).length, 1);
  assert.equal(markupProblems(en, { a: "Usa `x` y {np} para *esto*", b: { c: "simple" } }).length, 1);
  assert.equal(markupProblems(en, { a: "Usa `x` y {fp} para esto", b: { c: "simple" } }).length, 1);
  assert.equal(markupProblems(en, { a: "Usa `x` y {fp} para *esto*", b: { c: " " } }).length, 1);
});

test("every page that can be shared carries the card of its language, and the manifest and the icons exist", () => {
  const png = (file) => { const b = readFileSync(join(dist, file)); return [b.readUInt32BE(0), b.readUInt32BE(16), b.readUInt32BE(20)]; };
  for (const name of ["en", "pt-br", "es", "zh-cn"]) assert.deepEqual(png(`og/${name}.png`), [0x89504e47, 1200, 630], name);
  for (const p of built.pages) {
    const want = `https://ranzip.com/og/${p.locale.toLowerCase()}.png`;
    assert.ok(p.html.includes(`<meta property="og:image" content="${want}">`) && p.html.includes(`<meta name="twitter:image" content="${want}">`), `${p.path}: card`);
    assert.ok(p.html.includes('<meta name="twitter:card" content="summary_large_image">'), `${p.path}: twitter card`);
  }
  const manifest = JSON.parse(readFileSync(join(dist, "site.webmanifest"), "utf8"));
  assert.equal(manifest.name, "Ranzip");
  assert.match(manifest.theme_color, /^#[0-9a-f]{6}$/);
  for (const icon of manifest.icons) assert.ok(statSync(join(dist, icon.src)).size > 100, icon.src);
  const ico = readFileSync(join(dist, "favicon.ico"));
  assert.deepEqual([ico.readUInt16LE(2), ico.readUInt16LE(4)], [1, 1], "an .ico that holds one image");
  assert.equal(ico.readUInt32BE(22), 0x89504e47, "of PNG");
});

test("a card that is missing or the wrong size stops the build check", () => {
  const dir = mkdtempSync(join(tmpdir(), "ranzip-card-"));
  try {
    cpSync(dist, dir, { recursive: true });
    writeFileSync(join(dir, "og", "es.png"), Buffer.alloc(64));
    const problems = checkSite({ dist: dir, ...built });
    assert.ok(problems.some((m) => m.includes("is not a 1200 x 630 PNG")), problems.slice(0, 3).join("\n"));
    rmSync(join(dir, "og", "en.png"));
    assert.ok(checkSite({ dist: dir, ...built }).some((m) => m.includes("is not a file of the site")));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test("the stylesheet and the script stay small", () => {
  const gz = async (file) => (await import("node:zlib")).gzipSync(readFileSync(file)).length;
  return Promise.all(
    walk(join(dist, "assets")).filter((f) => /\.(css|js)$/.test(f)).map(async (f) => {
      const limit = f.endsWith(".css") ? 80 * 1024 : 60 * 1024;
      assert.ok((await gz(f)) < limit, `${f} is over ${limit} bytes gzipped`);
    }),
  );
});
