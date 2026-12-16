// Builds the website into `dist`: one landing page per language from template.html and i18n/<code>.json, then the sitemap
// and the files GitHub Pages needs. Everything is written to be served from any folder (see urls.mjs).

import { execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync, statSync, writeFileSync } from "node:fs";
import { dirname, join, relative } from "node:path";
import { demoFingerprint } from "./demo.mjs";
import { downloads } from "./downloads.mjs";
import { webpSize } from "./imagesize.mjs";
import { minifyCss, minifyHtml, minifyJs } from "./minify.mjs";
import { escapeHtml, render } from "./template.mjs";
import { href, rootPrefix } from "./urls.mjs";

const hash = (buf) => createHash("sha256").update(buf).digest("hex").slice(0, 10);

function walk(dir) {
  return readdirSync(dir).flatMap((n) => {
    const p = join(dir, n);
    return statSync(p).isDirectory() ? walk(p) : [p];
  });
}

/** The version of the workspace, from the root Cargo.toml: the site never says another one than the program. */
export function cargoVersion(repoRoot) {
  const toml = readFileSync(join(repoRoot, "Cargo.toml"), "utf8");
  const m = /^\[workspace\.package\][\s\S]*?^version\s*=\s*"([^"]+)"/m.exec(toml);
  if (!m) throw new Error("no [workspace.package] version in Cargo.toml");
  return m[1];
}

/** The day the newest of `files` (paths from the repository root) was last committed, or today when git cannot say. */
export function lastModified(repoRoot, files) {
  let newest = 0;
  for (const f of files) {
    try {
      const out = execFileSync("git", ["log", "-1", "--format=%ct", "--", f], { cwd: repoRoot, encoding: "utf8", stdio: ["ignore", "pipe", "ignore"] }).trim();
      if (out) newest = Math.max(newest, Number(out));
    } catch {
      // No git here: the fallback below applies.
    }
  }
  return new Date(newest ? newest * 1000 : Date.now()).toISOString().slice(0, 10);
}

/**
 * Builds the site.
 *   root      the site folder (site.json, template.html, i18n/, assets/, static/)
 *   repoRoot  the repository (Cargo.toml for the version, git for the dates)
 *   dist      where to write
 *   palette   the colours of the logo (palette.mjs): their variables go in front of the stylesheet, and the marks into every page
 *   facts     numbers counted from the repository, offered to the pages as {{facts.…}}
 *   docs      the slugs of the guides that the site publishes; {{links.<slug>}} is the page of a guide there, or its file on GitHub
 *   extra     (context) => pages   more pages, built after the landing pages (the documentation)
 * Returns { site, strings, pages, assets, problems }. Each page is { path, html, kind, locale, title, description, lastmod, alternates }.
 */
export async function buildSite({ root, repoRoot, dist, palette, facts, docs, extra }) {
  const site = JSON.parse(readFileSync(join(root, "site.json"), "utf8"));
  site.version = cargoVersion(repoRoot);
  const problems = [...(palette?.problems ?? [])];

  rmSync(dist, { recursive: true, force: true });
  mkdirSync(join(dist, "assets"), { recursive: true });

  // Assets get a hash in their name, so they can be cached for ever. Fonts and images come first, so the stylesheet can
  // point at their final names; inside the stylesheet a name is relative to the stylesheet itself.
  const assets = {};
  const writeAsset = (rel, body) => {
    const dot = rel.lastIndexOf(".");
    const name = `${rel.slice(0, dot)}.${hash(body)}${rel.slice(dot)}`;
    assets[rel] = `assets/${name}`;
    mkdirSync(dirname(join(dist, "assets", name)), { recursive: true });
    writeFileSync(join(dist, "assets", name), body);
  };
  const assetFiles = existsSync(join(root, "assets")) ? walk(join(root, "assets")).map((file) => ({ file, rel: relative(join(root, "assets"), file).split("\\").join("/") })) : [];
  for (const { file, rel } of assetFiles.filter((a) => !/\.(css|js)$/.test(a.rel))) writeAsset(rel, readFileSync(file));
  for (const { file, rel } of assetFiles.filter((a) => a.rel.endsWith(".css"))) {
    const css = ((rel === "styles.css" && palette?.css) || "") + readFileSync(file, "utf8").replace(/url\("([^"]+)"\)/g, (m, u) => {
      if (/^(data:|https?:)/.test(u)) return m;
      if (!assets[u]) throw new Error(`the stylesheet points at ${u}, which is not an asset`);
      return `url("${assets[u].slice("assets/".length)}")`;
    });
    writeAsset(rel, Buffer.from(minifyCss(css)));
  }
  for (const { file, rel } of assetFiles.filter((a) => a.rel.endsWith(".js"))) writeAsset(rel, Buffer.from(minifyJs(readFileSync(file, "utf8"))));
  const asset = (rel) => {
    if (!assets[rel]) throw new Error(`no such asset: ${rel}`);
    return assets[rel];
  };

  // The pictures: img/<name>-<width>.webp are the same picture at several widths. Each one is offered to a page as
  // img.<name>.src, .srcset, .width and .height (the size of src), with the links already relative to that page.
  const pictures = {};
  for (const rel of Object.keys(assets)) {
    const m = /^img\/(.+)-(\d+)\.webp$/.exec(rel);
    if (!m) continue;
    const size = webpSize(readFileSync(join(dist, assets[rel])));
    (pictures[m[1]] ??= []).push({ path: assets[rel], ...size });
  }
  const picturesFor = (prefix) =>
    Object.fromEntries(
      Object.entries(pictures).map(([name, list]) => {
        const sorted = [...list].sort((a, b) => a.width - b.width);
        const main = [...sorted].reverse().find((i) => i.width <= 1600) ?? sorted.at(-1);
        return [name.replace(/-/g, "_"), { src: prefix + main.path, srcset: sorted.map((i) => `${prefix + i.path} ${i.width}w`).join(", "), width: main.width, height: main.height }];
      }),
    );

  /** A template with its {{> partial}} includes filled in from partials/. */
  const loadTemplate = (file) =>
    readFileSync(join(root, file), "utf8").replace(/\{\{> ([\w-]+)\}\}/g, (_, name) => readFileSync(join(root, "partials", `${name}.html`), "utf8"));

  const strings = {};
  for (const l of site.locales) strings[l.code] = JSON.parse(readFileSync(join(root, "i18n", `${l.code}.json`), "utf8"));

  const canonical = (path) => `${site.url}/${path}`;

  // Where a guide lives: on this site once it is published here, on GitHub until then. A name in a template is the slug with
  // its dashes as underscores ({{links.getting_started}}); docs_home is the list of guides.
  const guideSlugs = (existsSync(join(repoRoot, "docs")) ? readdirSync(join(repoRoot, "docs")) : []).filter((n) => n.endsWith(".md")).map((n) => n.slice(0, -3));
  const linksFor = (prefix) => {
    const links = {
      docs_home: docs ? `${prefix}docs/` : `${site.repo}/tree/main/docs`,
      changelog: `${site.repo}/blob/main/CHANGELOG.md`,
      security: `${site.repo}/blob/main/SECURITY.md`,
      license: `${site.repo}/blob/main/LICENSE`,
      issues: `${site.repo}/issues`,
      discussions: `${site.repo}/discussions`,
    };
    for (const slug of guideSlugs) links[slug.replace(/-/g, "_")] = docs?.has(slug) ? `${prefix}docs/${slug}/` : `${site.repo}/blob/main/docs/${slug}.md`;
    return links;
  };

  /** What every page of a locale shares. `path` is the page's own path; `alternates` are its translations. */
  function pageScope(l, path, alternates, own = {}) {
    const t = strings[l.code];
    const prefix = rootPrefix(path);
    const links = alternates
      .map((a) => `<link rel="alternate" hreflang="${a.hreflang}" href="${canonical(a.path)}">`)
      .concat(alternates.length ? `<link rel="alternate" hreflang="x-default" href="${canonical(alternates[0].path)}">` : [])
      .join("\n");
    const ogAlt = site.locales
      .filter((o) => o.code !== l.code && alternates.some((a) => a.hreflang === o.hreflang))
      .map((o) => `<meta property="og:locale:alternate" content="${o.og}">`)
      .join("\n");
    return {
      ...t,
      site,
      facts: facts ?? {},
      dl: downloads(site, site.version),
      links: linksFor(prefix),
      palette: palette?.colors ?? {},
      demoFp: demoFingerprint(),
      brand: palette ? { mark1: palette.mark("mark-a"), mark2: palette.mark("mark-b"), flame: palette.flameSvg } : {},
      locale: l,
      img: picturesFor(prefix),
      switcher: site.locales.map((o) => ({
        label: o.label,
        href: href(path, alternates.find((a) => a.hreflang === o.hreflang)?.path ?? o.path),
        hreflang: o.hreflang,
        lang: o.lang,
        current: o.code === l.code ? ' aria-current="true"' : "",
      })),
      page: {
        lang: l.lang,
        code: l.code,
        root: prefix,
        path,
        home: prefix + l.path,
        canonical: canonical(path),
        alternates: links,
        ogLocale: l.og,
        ogAlt,
        css: asset("styles.css"),
        js: asset("main.js"),
        icon: palette
          ? [`<link rel="icon" href="${prefix}favicon.svg" type="image/svg+xml">`, `<link rel="icon" href="${prefix}favicon.ico" sizes="48x48">`, `<link rel="apple-touch-icon" href="${prefix}apple-touch-icon.png">`, `<link rel="manifest" href="${prefix}site.webmanifest">`].join("\n")
          : "",
        ogImage: `${site.url}/og/${l.code.toLowerCase()}.png`,
        font: { inter: assets["fonts/inter.woff2"] ?? "", serif: assets["fonts/instrument-serif-italic.woff2"] ?? "" },
        ...own,
      },
    };
  }

  const context = {
    root, repoRoot, dist, site, strings, asset, assets, loadTemplate, pageScope, canonical, render, minifyHtml, escapeHtml, problems,
    imageSize: (path) => webpSize(readFileSync(join(dist, path))),
    lastModified: (files) => lastModified(repoRoot, files),
  };

  const pages = [];
  const write = (path, html) => {
    const dir = join(dist, path);
    mkdirSync(dir, { recursive: true });
    writeFileSync(join(dir, "index.html"), html);
  };

  const template = loadTemplate("template.html");
  const alternatesOfLanding = site.locales.map((o) => ({ hreflang: o.hreflang, path: o.path }));
  for (const l of site.locales) {
    const t = strings[l.code];
    const html = minifyHtml(render(template, [pageScope(l, l.path, alternatesOfLanding, { jsonld: landingJsonLd(site, t, l, alternatesOfLanding) })]));
    write(l.path, html);
    pages.push({
      path: l.path,
      html,
      kind: "landing",
      locale: l.code,
      title: t.meta.title,
      description: t.meta.description,
      lastmod: lastModified(repoRoot, ["site/template.html", `site/i18n/${l.code}.json`, "site/site.json", "site/assets/styles.css"]),
      alternates: alternatesOfLanding,
    });
  }

  if (extra) for (const p of await extra(context)) pages.push(p);

  // The page GitHub Pages serves for any address that is not a page. It can be asked for at any depth, so it is the one page
  // that links from the root of the site.
  if (existsSync(join(root, "404.html"))) {
    const l = site.locales[0];
    const scope = pageScope(l, "", [], {});
    scope.page.root = "/";
    scope.page.home = "/";
    scope.page.icon = scope.page.icon && ['<link rel="icon" href="/favicon.svg" type="image/svg+xml">', '<link rel="icon" href="/favicon.ico" sizes="48x48">', '<link rel="apple-touch-icon" href="/apple-touch-icon.png">', '<link rel="manifest" href="/site.webmanifest">'].join("\n");
    scope.links = linksFor("/");
    scope.img = picturesFor("/");
    scope.switcher = site.locales.map((o) => ({ label: o.label, href: `/${o.path}`, hreflang: o.hreflang, lang: o.lang, current: o.code === l.code ? ' aria-current="true"' : "" }));
    writeFileSync(join(dist, "404.html"), minifyHtml(render(loadTemplate("404.html"), [scope])));
  }

  // Sitemap: every page once, with the day it last changed (Google reads lastmod and ignores changefreq and priority) and its translations.
  const alternatesXml = (list) =>
    list.length < 2
      ? ""
      : list
          .map((a) => `<xhtml:link rel="alternate" hreflang="${a.hreflang}" href="${canonical(a.path)}"/>`)
          .concat(`<xhtml:link rel="alternate" hreflang="x-default" href="${canonical(list[0].path)}"/>`)
          .join("");
  writeFileSync(
    join(dist, "sitemap.xml"),
    `<?xml version="1.0" encoding="UTF-8"?><urlset xmlns="http://www.sitemaps.org/schemas/sitemap/0.9" xmlns:xhtml="http://www.w3.org/1999/xhtml">${pages
      .filter((p) => p.sitemap !== false)
      .map((p) => `<url><loc>${canonical(p.path)}</loc><lastmod>${p.lastmod}</lastmod>${alternatesXml(p.alternates)}</url>`)
      .join("")}</urlset>\n`,
  );

  // The mark of the logo is the icon of every tab.
  if (palette) {
    writeFileSync(join(dist, "favicon.svg"), palette.svg);
    const manifest = {
      name: site.name,
      short_name: site.name,
      description: strings[site.locales[0].code].meta.description,
      start_url: "/",
      display: "browser",
      background_color: palette.colors.ink0,
      theme_color: palette.colors.ink0,
      icons: [
        { src: "/icon-192.png", sizes: "192x192", type: "image/png" },
        { src: "/icon-512.png", sizes: "512x512", type: "image/png" },
        { src: "/favicon.svg", sizes: "any", type: "image/svg+xml" },
      ],
    };
    writeFileSync(join(dist, "site.webmanifest"), `${JSON.stringify(manifest, null, 2)}\n`);
  }

  // Static files (CNAME, robots.txt, the manifest, icons, .nojekyll) are copied as they are.
  if (existsSync(join(root, "static"))) cpSync(join(root, "static"), dist, { recursive: true });

  return { site, strings, pages, assets, problems, context };
}

/** The structured data of a landing page: the site, and the program it presents. */
function landingJsonLd(site, t, l, alternates) {
  const url = `${site.url}/${l.path}`;
  return JSON.stringify({
    "@context": "https://schema.org",
    "@graph": [
      { "@type": "WebSite", "@id": `${site.url}/#site`, url: `${site.url}/`, name: site.name, inLanguage: alternates.map((a) => a.hreflang) },
      {
        "@type": "SoftwareApplication",
        "@id": `${site.url}/#app`,
        name: site.name,
        url,
        description: t.meta.description,
        inLanguage: l.hreflang,
        applicationCategory: "DeveloperApplication",
        operatingSystem: "macOS, Windows, Linux",
        softwareVersion: site.version,
        license: "https://opensource.org/license/mit",
        isAccessibleForFree: true,
        offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
        downloadUrl: site.releases,
        codeRepository: site.repo,
        ...(site.author ? { author: { "@type": "Person", name: site.author.name, url: site.author.github } } : {}),
      },
    ],
  }).replace(/</g, "\\u003c");
}

export const SITE_FILES = ["sitemap.xml", "robots.txt", "CNAME", ".nojekyll", "404.html"];
