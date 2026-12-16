// The documentation on the site: every docs/*.md, rendered from the same Markdown that the repository shows, one page per guide
// at docs/<slug>/ (and under each language's folder, in English, with the chrome in that language), a page that lists them
// all, and the index that the search reads.

import { existsSync, mkdirSync, readFileSync, readdirSync, writeFileSync } from "node:fs";
import { join, posix } from "node:path";
import { plain, render as markdown } from "./markdown.mjs";
import { href as relative, rootPrefix } from "./urls.mjs";

/** The width of a text as a search result counts it: a CJK character takes two. */
export const weight = (s) => [...s].reduce((n, c) => n + (/[⺀-鿿＀-￯]/.test(c) ? 2 : 1), 0);

/** `text` cut at a word so it is at most `max` wide, with an ellipsis when it was cut. */
export function cut(text, max) {
  if (weight(text) <= max) return text;
  let out = "";
  for (const word of text.split(/(?<=\s)/)) {
    if (weight(out + word) > max - 1) break;
    out += word;
  }
  return out.trimEnd().replace(/[,;:.\s–-]+$/, "") + "…";
}

const fit = (candidates, min, max) => candidates.find((c) => weight(c) >= min && weight(c) <= max);

/** The sections of docs.json and the guides they list; `problems` says what does not add up with docs/. */
export function docsConfig(root, repoRoot) {
  const config = JSON.parse(readFileSync(join(root, "docs.json"), "utf8"));
  const problems = [];
  const entries = config.sections.flatMap((s) => s.pages.map((slug) => ({ slug, section: s.id })));
  const seen = new Set();
  for (const e of entries) {
    if (seen.has(e.slug)) problems.push(`docs.json lists ${e.slug} twice`);
    seen.add(e.slug);
    if (!existsSync(join(repoRoot, "docs", `${e.slug}.md`))) problems.push(`docs.json lists ${e.slug}, which is not in docs/`);
  }
  const files = existsSync(join(repoRoot, "docs")) ? readdirSync(join(repoRoot, "docs")).filter((n) => n.endsWith(".md")) : [];
  for (const f of files) if (!seen.has(f.slice(0, -3))) problems.push(`docs/${f} is not in docs.json, so the site would not show it`);
  return { sections: config.sections, entries, slugs: new Set(entries.map((e) => e.slug)), problems };
}

/** Where a link written in a guide goes on the site: another guide, an address, or the file on GitHub. */
export function rewriteLink(link, { from, localePrefix, slugs, repo }) {
  if (/^([a-z][a-z0-9+.-]*:|#|\/\/)/i.test(link)) return link;
  const [file, hash] = link.split("#");
  const tail = hash ? `#${hash}` : "";
  if (!file) return link;
  const target = posix.normalize(posix.join("docs", file));
  if (target.startsWith("..")) return link;
  const guide = /^docs\/([\w-]+)\.md$/.exec(target);
  if (guide && slugs.has(guide[1])) return relative(from, `${localePrefix}docs/${guide[1]}/`) + tail;
  if (target === "docs" || target === "docs/") return relative(from, `${localePrefix}docs/`) + tail;
  const kind = /\.[a-z0-9]+$/i.test(target) ? "blob" : "tree";
  return `${repo}/${kind}/main/${target.replace(/\/$/, "")}${tail}`;
}

const decode = (s) => s.replace(/&lt;/g, "<").replace(/&gt;/g, ">").replace(/&quot;/g, '"').replace(/&#39;/g, "'").replace(/&amp;/g, "&");
const strip = (html) => decode(html.replace(/<a class="h-anchor"[^>]*>.*?<\/a>/g, "").replace(/<[^>]+>/g, " ")).replace(/\s+/g, " ").trim();

/** The sections of a rendered guide, for the search: the text under each h2 and h3. */
export function sectionsOf(html) {
  return html
    .split(/(?=<h[23] id=")/)
    .map((chunk) => {
      const h = /^<h([23]) id="([^"]+)">(.*?)<\/h\1>/s.exec(chunk);
      return { id: h?.[2] ?? "", heading: h ? strip(h[3]) : "", text: strip(h ? chunk.slice(h[0].length) : chunk) };
    })
    .filter((s) => s.text || s.heading);
}

/** The search index of all the guides: one entry per section, kept short so the whole list stays small. */
export function searchIndex(guides) {
  return guides.flatMap((g) => sectionsOf(g.html).map((s) => ({ p: g.slug, t: g.title, h: s.heading, a: s.id, x: cut(s.text, 260) })));
}

/** The description of a page: its opening paragraphs, joined until they are long enough, cut to fit. */
export function describe(paragraphs, fallback, min = 110, max = 165) {
  let text = "";
  for (const p of paragraphs) {
    text = text ? `${text} ${p}` : p;
    if (weight(text) >= min) break;
  }
  if (weight(text) < min) text = text ? `${text} ${fallback}` : fallback;
  return cut(text, max);
}

/** Builds every documentation page. `ctx` is the context buildSite gives to `extra`. */
export async function buildDocs(ctx) {
  const { root, repoRoot, dist, site, strings, assets, asset, loadTemplate, pageScope, canonical, render, minifyHtml, escapeHtml, lastModified } = ctx;
  const { sections, entries, slugs, problems } = docsConfig(root, repoRoot);
  const template = loadTemplate("docs.html");
  const pages = [];
  const found = [];

  // The Markdown of each guide, rendered once for its title and its paragraphs; the pages render it again for their own links.
  const source = Object.fromEntries(entries.map((e) => [e.slug, readFileSync(join(repoRoot, "docs", `${e.slug}.md`), "utf8")]));
  const imageFor = (src, alt, problemsOf) => {
    const name = posix.basename(src).replace(/\.[a-z]+$/i, "");
    const sizes = Object.keys(assets)
      .map((k) => new RegExp(`^img/docs/${name}-(\\d+)\\.webp$`).exec(k))
      .filter(Boolean)
      .map((m) => ({ width: Number(m[1]), path: assets[m[0]] }))
      .sort((a, b) => a.width - b.width);
    if (!sizes.length) {
      problemsOf.push(`a guide shows ${src}, and the site has no picture of it (site/assets/img/docs/${name}-<width>.webp)`);
      return null;
    }
    return { sizes, name, alt };
  };

  for (const l of site.locales) {
    const t = strings[l.code];
    const localePrefix = l.path;
    const english = l.code === site.locales[0].code;
    const base = `${localePrefix}docs/`;
    const alternatesOf = (rest) => site.locales.map((o) => ({ hreflang: o.hreflang, path: `${o.path}docs/${rest}` }));
    const flat = entries.map((e) => e.slug);

    const rendered = {};
    for (const e of entries) {
      const path = `${base}${e.slug}/`;
      const prefix = rootPrefix(path);
      const out = markdown(source[e.slug], {
        link: (h) => rewriteLink(h, { from: path, localePrefix, slugs, repo: site.repo }),
        image: (src, alt) => {
          const img = imageFor(src, alt, problems);
          if (!img) return null;
          const big = img.sizes.at(-1);
          const meta = ctx.imageSize(big.path);
          return { src: prefix + big.path, srcset: img.sizes.map((s) => `${prefix + s.path} ${s.width}w`).join(", "), width: meta.width, height: meta.height };
        },
      });
      rendered[e.slug] = { ...out, slug: e.slug, section: e.section, path, title: out.title || e.slug };
    }

    const sectionLabel = (id) => t.docs.sections[id];
    const sideFor = (from, currentSlug) =>
      sections.map((s) => ({
        label: sectionLabel(s.id),
        items: s.pages.map((slug) => ({ title: rendered[slug].title, href: relative(from, `${base}${slug}/`), current: slug === currentSlug ? ' aria-current="page"' : "" })),
      }));

    // One page for each guide.
    for (const e of entries) {
      const g = rendered[e.slug];
      const path = g.path;
      const idx = flat.indexOf(e.slug);
      const prefix = rootPrefix(path);
      const titleOptions = [t.docs.title_a, t.docs.title_b, t.docs.title_c].map((f) => f.replace("{h1}", g.title));
      const title = fit(titleOptions, 30, 62) ?? titleOptions.at(-1);
      if (!fit(titleOptions, 30, 62)) problems.push(`${path}: no title for "${g.title}" fits 30 to 62 wide`);
      const own = describe(g.paragraphs, t.docs.description_fallback);
      // The same English text on every language's page would be the same description on four pages: say which page it is.
      const description = english ? own : cut(`${t.docs.in_english} ${own}`, 165);
      const canonicalPath = `docs/${e.slug}/`;
      const lastmod = lastModified([`docs/${e.slug}.md`, "site/docs.json", "site/docs.html"]);
      const toc = g.headings.filter((h) => h.level === 2 || h.level === 3).map((h) => ({ id: h.id, text: h.text, level: h.level }));
      const switcherAlternates = alternatesOf(`${e.slug}/`);
      const scope = pageScope(l, path, switcherAlternates, {
        canonical: canonical(canonicalPath),
        alternates: "",
        docsjs: asset("docs.js"),
        jsonld: docJsonLd({ site, t, l, g, title, description, canonicalPath, lastmod, english }),
      });
      Object.assign(scope, {
        meta: { title, description },
        doc: {
          index: false,
          title: g.title,
          html: g.html,
          section: sectionLabel(e.section),
          edit: `${site.repo}/edit/main/docs/${e.slug}.md`,
          translated: !english,
          english_href: relative(path, canonicalPath),
        },
        toc,
        side: sideFor(path, e.slug),
        prev: idx > 0 ? [{ title: rendered[flat[idx - 1]].title, href: relative(path, `${base}${flat[idx - 1]}/`) }] : [],
        next: idx < flat.length - 1 ? [{ title: rendered[flat[idx + 1]].title, href: relative(path, `${base}${flat[idx + 1]}/`) }] : [],
        search: { index: `${prefix}docs/search.json` },
      });
      const html = minifyHtml(render(template, [scope]));
      const dir = join(dist, path);
      mkdirSync(dir, { recursive: true });
      writeFileSync(join(dir, "index.html"), html);
      pages.push({ path, html, kind: "docs", locale: l.code, title, description, lastmod, alternates: [], canonicalPath, sitemap: english });
      found.push({ slug: e.slug, title: g.title, html: g.html });
    }

    // The page that lists them all.
    const homePath = base;
    const homeScope = pageScope(l, homePath, alternatesOf(""), { canonical: canonical("docs/"), alternates: "", docsjs: asset("docs.js"), jsonld: JSON.stringify({ "@context": "https://schema.org", "@type": "CollectionPage", name: t.docs.home_title, url: canonical("docs/"), inLanguage: "en" }) });
    const cards = sections.map((s) => ({
      label: sectionLabel(s.id),
      items: s.pages.map((slug) => ({ title: rendered[slug].title, href: relative(homePath, `${base}${slug}/`), summary: cut(rendered[slug].summary || "", 130) })),
    }));
    Object.assign(homeScope, {
      meta: { title: t.docs.home_title, description: t.docs.home_description },
      doc: { index: true, title: t.docs.home_h1, html: "", section: "", edit: "", translated: !english, english_href: "" },
      toc: [],
      side: sideFor(homePath, ""),
      cards,
      prev: [],
      next: [],
      search: { index: `${rootPrefix(homePath)}docs/search.json` },
    });
    const homeHtml = minifyHtml(render(template, [homeScope]));
    mkdirSync(join(dist, homePath), { recursive: true });
    writeFileSync(join(dist, homePath, "index.html"), homeHtml);
    pages.push({ path: homePath, html: homeHtml, kind: "docs-home", locale: l.code, title: t.docs.home_title, description: t.docs.home_description, lastmod: lastModified(["site/docs.json", "site/docs.html", ...entries.map((e) => `docs/${e.slug}.md`)]), alternates: [], canonicalPath: "docs/", sitemap: english });
  }

  // The index the search reads: the guides are English, so one list serves every language.
  mkdirSync(join(dist, "docs"), { recursive: true });
  writeFileSync(join(dist, "docs", "search.json"), JSON.stringify(searchIndex(found.slice(0, entries.length))));
  for (const p of problems) ctx.problems.push(p);
  return pages;
}

function docJsonLd({ site, t, l, g, title, description, canonicalPath, lastmod, english }) {
  const url = `${site.url}/${canonicalPath}`;
  return JSON.stringify({
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "TechArticle",
        headline: g.title,
        name: title,
        description,
        inLanguage: "en",
        url,
        mainEntityOfPage: url,
        dateModified: lastmod,
        ...(site.author ? { author: { "@type": "Person", name: site.author.name, url: site.author.github } } : {}),
        publisher: { "@type": "Organization", name: site.name, url: `${site.url}/` },
      },
      {
        "@type": "BreadcrumbList",
        itemListElement: [
          { "@type": "ListItem", position: 1, name: site.name, item: `${site.url}/` },
          { "@type": "ListItem", position: 2, name: t.docs.home_h1, item: `${site.url}/docs/` },
          { "@type": "ListItem", position: 3, name: g.title, item: url },
        ],
      },
    ],
  }).replace(/</g, "\\u003c");
}
