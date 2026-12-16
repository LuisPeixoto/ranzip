// The checks that stop a bad site from going out. `checkSite` returns the problems; an empty list means the site is sound.

import { existsSync, readFileSync, statSync } from "node:fs";
import { join } from "node:path";
import { SITE_FILES } from "./build.mjs";
import { keysOf } from "./template.mjs";
import { resolveLink } from "./urls.mjs";

/** Width as search results count it: CJK characters take two. */
export const weight = (s) => [...s].reduce((n, c) => n + (/[⺀-鿿＀-￯]/.test(c) ? 2 : 1), 0);

const count = (html, re) => (html.match(re) || []).length;
const idsOf = (html) => [...html.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]);

/** The links and sources of a page: href, src and each address of a srcset. */
function linksOf(html) {
  const found = [];
  for (const m of html.matchAll(/\s(?:href|src)="([^"]*)"/g)) found.push(m[1]);
  for (const m of html.matchAll(/\ssrcset="([^"]*)"/g)) for (const part of m[1].split(",")) found.push(part.trim().split(/\s+/)[0]);
  return found;
}

/** What a sentence carries besides words: its `{name}` slots, its `code` spans and its *emphasis*. */
const markupOf = (text) => ({
  slots: [...text.matchAll(/\{(\w+)\}/g)].map((m) => m[1]).sort().join(","),
  code: (text.match(/`/g) || []).length,
  emphasis: (text.match(/\*/g) || []).length,
});

/** The sentences of a translation that lost a slot, a code span or an emphasis of the English one, or are empty. */
export function markupProblems(reference, translation, path = "") {
  const found = [];
  if (typeof reference === "string") {
    if (typeof translation !== "string") return [`${path} is not a sentence`];
    if (!translation.trim()) found.push(`${path} is empty`);
    const a = markupOf(reference);
    const b = markupOf(translation);
    if (a.slots !== b.slots) found.push(`${path} has the slots {${b.slots}}, English has {${a.slots}}`);
    if (a.code !== b.code) found.push(`${path} has ${b.code} backticks, English has ${a.code}`);
    if (a.emphasis !== b.emphasis) found.push(`${path} has ${b.emphasis} asterisks, English has ${a.emphasis}`);
    return found;
  }
  if (reference && typeof reference === "object" && translation && typeof translation === "object") {
    for (const [k, v] of Object.entries(reference)) if (k in translation) found.push(...markupProblems(v, translation[k], path ? `${path}.${k}` : k));
  }
  return found;
}

export function checkSite({ dist, site, strings, pages }) {
  const problems = [];
  const fail = (msg) => problems.push(msg);

  // 1. Every language has exactly the keys of the first one (English).
  const [first, ...others] = site.locales;
  const reference = new Set(keysOf(strings[first.code]));
  for (const l of others) {
    const own = new Set(keysOf(strings[l.code]));
    for (const k of reference) if (!own.has(k)) fail(`${l.code}: missing ${k}`);
    for (const k of own) if (!reference.has(k)) fail(`${l.code}: extra ${k}`);
    for (const m of markupProblems(strings[first.code], strings[l.code])) fail(`${l.code}: ${m}`);
  }

  const byPath = new Map(pages.map((p) => [p.path, p]));
  const titles = new Map();
  const descriptions = new Map();

  for (const p of pages) {
    const at = (msg) => fail(`${p.path || "/"} (${p.locale}): ${msg}`);
    const html = p.html;

    // 2. Title and description: unique, and a width search results show whole (CJK counts double).
    if (weight(p.title) < 30 || weight(p.title) > 62) at(`title is ${weight(p.title)} wide (30 to 62): ${p.title}`);
    if (weight(p.description) < 110 || weight(p.description) > 165) at(`description is ${weight(p.description)} wide (110 to 165)`);
    for (const [map, what, value] of [[titles, "title", p.title], [descriptions, "description", p.description]]) {
      if (map.has(value)) at(`${what} is the same as ${map.get(value) || "/"}`);
      else map.set(value, p.path);
    }
    if (!html.includes(`<title>${p.title.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;")}</title>`)) at("the <title> is not the title of the page");

    // 3. Markup rules.
    if (count(html, /<h1[\s>]/g) !== 1) at(`needs exactly one h1, has ${count(html, /<h1[\s>]/g)}`);
    const lang = site.locales.find((l) => l.code === p.locale)?.lang;
    if (!new RegExp(`<html[^>]*lang="${lang}"`).test(html)) at("html lang is wrong");
    const card = html.match(/<meta property="og:image" content="([^"]+)"/)?.[1];
    if (card) {
      const file = join(dist, card.startsWith(`${site.url}/`) ? card.slice(site.url.length + 1) : "\0");
      if (!existsSync(file)) at(`og:image ${card} is not a file of the site`);
      else {
        const png = readFileSync(file);
        const sized = png.length > 24 && png.readUInt32BE(0) === 0x89504e47 && png.readUInt32BE(16) === 1200 && png.readUInt32BE(20) === 630;
        if (!sized) at(`og:image ${card} is not a 1200 x 630 PNG`);
      }
      if (!html.includes(`<meta name="twitter:image" content="${card}">`)) at("twitter:image does not match og:image");
    } else if (p.kind !== "notfound" && p.locale && existsSync(join(dist, "og"))) at("og:image is missing");
    if (!html.includes(`<link rel="canonical" href="${site.url}/${p.canonicalPath ?? p.path}">`)) at("canonical is missing or wrong");
    for (const a of p.alternates) if (!html.includes(`hreflang="${a.hreflang}" href="${site.url}/${a.path}"`)) at(`hreflang ${a.hreflang} is missing`);
    if (p.alternates.length > 1 && !html.includes('hreflang="x-default"')) at("x-default is missing");
    for (const img of html.match(/<img\b[^>]*>/g) || []) for (const attr of ["alt", "width", "height", "src"]) if (!new RegExp(`\\s${attr}="`).test(img)) at(`an <img> has no ${attr}: ${img.slice(0, 90)}`);
    const ids = idsOf(html);
    for (const id of new Set(ids.filter((v, i) => ids.indexOf(v) !== i))) at(`duplicate id ${id}`);
    for (const a of html.match(/<a\b[^>]*>/g) || []) if (!/\shref="/.test(a)) at(`an <a> has no href: ${a}`);
    if (/\sstyle="/.test(html)) at("inline style attributes are not allowed");
    // Braces may be shown in code, as the guides do for the templates of workflows.
    const stripped = html.replace(/<script[\s\S]*?<\/script>/g, "").replace(/<pre\b[\s\S]*?<\/pre>/g, "").replace(/<code\b[\s\S]*?<\/code>/g, "");
    if (/\{\{|\}\}/.test(stripped)) at("an unresolved placeholder is left");
    for (const m of html.matchAll(/<a\b[^>]*\shref="[^"]*"[^>]*>/g)) if (/target="_blank"/.test(m[0]) && !/rel="[^"]*noopener/.test(m[0])) at(`a link opens a new tab without rel="noopener": ${m[0].slice(0, 80)}`);
    for (const ld of html.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)) {
      try {
        JSON.parse(ld[1]);
      } catch (e) {
        at(`JSON-LD is not valid: ${e.message}`);
      }
    }

    // 4. Every link and source leads somewhere: a file that was built and, when it names a #section, one that exists.
    for (const link of linksOf(html)) {
      if (/^(https?:|mailto:|data:|tel:|javascript:)/i.test(link)) continue;
      if (/^\/(?!\/)/.test(link)) {
        at(`absolute link ${link}: links between pages are relative`);
        continue;
      }
      if (link === "") continue;
      const target = resolveLink(p.path, link);
      if (!target) {
        if (!/^\/\//.test(link)) at(`link ${link} leaves the site`);
        continue;
      }
      if (/\.md(#|$)/.test(link)) at(`link ${link} points at a Markdown file`);
      const file = join(dist, target.path, target.path === "" || target.path.endsWith("/") ? "index.html" : "");
      if (!existsSync(file) || !statSync(file).isFile()) {
        at(`link ${link} leads to ${target.path || "/"}, which was not built`);
        continue;
      }
      if (target.hash) {
        const page = byPath.get(target.path);
        if (page && !idsOf(page.html).includes(decodeURIComponent(target.hash))) at(`link ${link} has no target #${target.hash}`);
      }
    }
  }

  // The manifest names icons that exist.
  if (existsSync(join(dist, "site.webmanifest"))) {
    const manifest = JSON.parse(readFileSync(join(dist, "site.webmanifest"), "utf8"));
    for (const icon of manifest.icons ?? []) if (!existsSync(join(dist, icon.src.replace(/^\//, "")))) fail(`site.webmanifest names ${icon.src}, which is missing`);
  }

  // 5. Files that have to exist.
  for (const f of SITE_FILES) if (!existsSync(join(dist, f))) fail(`dist/${f} is missing`);
  const robots = existsSync(join(dist, "robots.txt")) ? readFileSync(join(dist, "robots.txt"), "utf8") : "";
  if (!robots.includes(`${site.url}/sitemap.xml`)) fail("robots.txt does not point to the sitemap");
  const cname = existsSync(join(dist, "CNAME")) ? readFileSync(join(dist, "CNAME"), "utf8").trim() : "";
  if (cname && `https://${cname}` !== site.url) fail(`CNAME says ${cname}, site.json says ${site.url}`);

  // 6. The sitemap lists every built page once, with a real date, and nothing that was not built.
  const xml = existsSync(join(dist, "sitemap.xml")) ? readFileSync(join(dist, "sitemap.xml"), "utf8") : "";
  const seen = new Set();
  for (const [, loc, rest] of xml.matchAll(/<url><loc>([^<]+)<\/loc>([\s\S]*?)<\/url>/g)) {
    if (seen.has(loc)) fail(`sitemap lists ${loc} twice`);
    seen.add(loc);
    const date = rest.match(/<lastmod>([^<]+)<\/lastmod>/)?.[1];
    if (!date || !/^\d{4}-\d{2}-\d{2}$/.test(date) || Number.isNaN(Date.parse(date))) fail(`sitemap: ${loc} has no valid lastmod`);
    else if (Date.parse(date) > Date.now() + 86_400_000) fail(`sitemap: ${loc} has a lastmod in the future (${date})`);
    const path = loc.replace(site.url + "/", "");
    if (!byPath.has(path)) fail(`sitemap lists ${loc}, which was not built`);
  }
  for (const p of pages) if (p.sitemap !== false && !seen.has(`${site.url}/${p.path}`)) fail(`sitemap does not list ${site.url}/${p.path}`);

  return problems;
}
