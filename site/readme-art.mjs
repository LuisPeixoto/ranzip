// Draws the art of the README into docs/readme/, in every language of the site. The drawing is in lib/readmeart.mjs; this file
// does the two things that need tools: it cuts the fonts down to the characters each picture uses (Python with fontTools and
// brotli) and it lets Chrome break the sentences into lines. The pictures are committed, so reading the README needs neither.
//
//   node site/readme-art.mjs           draw
//   node site/readme-art.mjs --check   verify what is committed; needs no Chrome and no Python (exit 1 on a problem)
//   RANZIP_CHROME=/path/to/chrome RANZIP_PYTHON=/path/to/python node site/readme-art.mjs
//
// Redraw when the sentences it uses in i18n/, the logo or the fonts change; --check says when that is due.

import { spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { findChrome } from "./brand.mjs";
import { palette } from "./lib/palette.mjs";
import { ART_DIR, FACES, ICONS, PIECES, blocksOf, checkArt, draw, faceOf, fileOf, fontFor, glyphs, icon, parts } from "./lib/readmeart.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(here, "..");
const site = JSON.parse(readFileSync(join(here, "site.json"), "utf8"));
const copy = Object.fromEntries(site.locales.map((l) => [l.code, JSON.parse(readFileSync(join(here, "i18n", `${l.code}.json`), "utf8"))]));

// Fixes each variable font at the weights used, keeps only the characters needed and writes woff2. Timestamps are left alone,
// so drawing twice from the same sources gives the same bytes.
const SUBSET = `
import json, sys
from fontTools.ttLib import TTFont
from fontTools import subset
from fontTools.varLib import instancer
for job in json.load(sys.stdin):
    font = TTFont(job["source"], recalcTimestamp=False)
    options = subset.Options()
    options.flavor = "woff2"
    options.layout_features = ["kern", "liga", "calt", "case", "tnum", "zero"]
    options.name_IDs = []
    options.recalc_timestamp = False
    cutter = subset.Subsetter(options)
    cutter.populate(text=job["text"])
    cutter.subset(font)
    if "fvar" in font:
        font = instancer.instantiateVariableFont(font, {a.axisTag: job["axes"].get(a.axisTag, a.defaultValue) for a in font["fvar"].axes})
    font.flavor = "woff2"
    font.save(job["out"])
`;

function subsetFonts(tmp, wanted) {
  const jobs = Object.entries(wanted).map(([face, text]) => ({ face, text, axes: FACES[face].axes, source: join(here, "assets/fonts", `${FACES[face].file}.woff2`), out: join(tmp, `${face}.woff2`) }));
  const python = process.env.RANZIP_PYTHON ?? "python3";
  const r = spawnSync(python, ["-c", SUBSET], { input: JSON.stringify(jobs), encoding: "utf8" });
  if (r.status !== 0) throw new Error(`cutting the fonts needs ${python} with fontTools and brotli (pip install fonttools brotli)\n${r.stderr ?? r.error}`);
  return Object.fromEntries(jobs.map((j) => [j.face, readFileSync(j.out).toString("base64")]));
}

// Runs in the page: where Chrome put every character, gathered into runs of one kind on one line.
function measure() {
  const out = {};
  for (const box of document.querySelectorAll("[data-id]")) {
    const origin = box.getBoundingClientRect();
    const line = parseFloat(box.style.lineHeight);
    const baseline = box.querySelector("i").offsetTop;
    const lines = [];
    for (const span of box.querySelectorAll("span")) {
      const node = span.firstChild;
      let at = 0;
      for (const char of node.textContent) {
        const range = document.createRange();
        range.setStart(node, at);
        range.setEnd(node, (at += char.length));
        const r = range.getBoundingClientRect();
        if (!r.width) continue;
        const index = Math.max(0, Math.floor((r.top + r.height / 2 - origin.top) / line));
        const row = (lines[index] ??= []);
        let run = row.at(-1);
        if (!run || run.span !== span) {
          if (char === " ") continue;
          row.push((run = { span, kind: span.className, text: "", x: r.left - origin.left, w: 0, pending: "" }));
        }
        if (char === " ") run.pending += char;
        else {
          run.text += run.pending + char;
          run.pending = "";
          run.w = r.right - origin.left - run.x;
        }
      }
    }
    out[box.dataset.id] = { baseline, lines: lines.filter(Boolean).map((row) => row.map(({ kind, text, x, w }) => ({ kind, text, x: +x.toFixed(2), w: +w.toFixed(2) }))) };
  }
  document.querySelector("pre").textContent = btoa(unescape(encodeURIComponent(JSON.stringify(out))));
}

const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;");

function measurePage(blocks, lang, faces) {
  const css = (face, size) => {
    const f = fontFor(face, lang);
    return `font-family:${f.family};font-weight:${f.weight};font-style:${f.style};font-size:${size}px`;
  };
  const boxes = blocks
    .map((b) => {
      const spans = parts(b.text)
        .map((p) => {
          const size = p.kind === "em" && !lang.startsWith("zh") ? b.size * 1.07 : p.kind === "code" ? b.size * 0.92 : b.size;
          const text = b.upper ? p.text.toLocaleUpperCase(lang) : p.text;
          return `<span class="${p.kind}" style='${css(faceOf(b, p.kind), size)};line-height:0'>${escape(text)}</span>`;
        })
        .join("");
      return `<div data-id="${b.id}" style='position:relative;width:${b.width}px;line-height:${b.line}px;letter-spacing:${b.tracking ?? 0}em;text-align:${b.align ?? "left"};${css(b.face, b.size)};margin-bottom:40px;text-wrap:balance'><i style="display:inline-block;width:0;height:0"></i>${spans}</div>`;
    })
    .join("\n");
  const load = Object.keys(faces)
    .map((face) => `document.fonts.load('${face === "serif" ? "italic " : ""}20px ${FACES[face].family}')`)
    .join(",");
  return `<!doctype html><html lang="${lang}"><meta charset="utf-8"><style>
${Object.entries(faces)
    .map(([face, data]) => `@font-face{font-family:${FACES[face].family};src:url(data:font/woff2;base64,${data})${face === "serif" ? ";font-style:italic" : ""}}`)
    .join("\n")}
body{margin:0;font-kerning:normal}
</style>
${boxes}
<pre></pre>
<script>${measure.toString()}
Promise.all([${load}]).then(() => document.fonts.ready).then(measure);</script>`;
}

function layoutOf(chrome, tmp, blocks, lang, faces) {
  const file = join(tmp, "measure.html");
  writeFileSync(file, measurePage(blocks, lang, faces));
  const r = spawnSync(chrome, ["--headless=new", "--disable-gpu", "--window-size=1800,2400", "--virtual-time-budget=5000", `--user-data-dir=${join(tmp, "profile")}`, "--dump-dom", pathToFileURL(file).href], { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, timeout: 60000 });
  const data = /<pre>([A-Za-z0-9+/=]+)<\/pre>/.exec(r.stdout ?? "")?.[1];
  if (!data) throw new Error("Chrome did not measure the text");
  return JSON.parse(Buffer.from(data, "base64").toString("utf8"));
}

function drawAll() {
  const chrome = findChrome();
  const pal = palette(repoRoot);
  const out = join(repoRoot, ART_DIR);
  mkdirSync(out, { recursive: true });
  const tmp = mkdtempSync(join(tmpdir(), "ranzip-readme-"));
  try {
    for (const locale of site.locales) {
      const t = copy[locale.code];
      for (const piece of PIECES) {
        const blocks = blocksOf(piece, t, locale.lang);
        const wanted = glyphs(blocks, locale.lang);
        // The numbers of the steps and the marks of the log are set in the mono face, which Chinese would otherwise not carry.
        wanted.mono = [...new Set([...(wanted.mono ?? ""), ..."12345›"])].sort().join("");
        const fonts = subsetFonts(tmp, wanted);
        const layout = layoutOf(chrome, tmp, blocks, locale.lang, fonts);
        const file = join(out, fileOf(piece, locale));
        writeFileSync(file, draw(piece, { pal, t, lang: locale.lang, layout, fonts }));
        console.log(`drew ${file}`);
      }
    }
    for (const name of Object.keys(ICONS)) writeFileSync(join(out, `icon-${name}.svg`), icon(name, pal));
    console.log(`drew ${Object.keys(ICONS).length} icons`);
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

if (process.argv.includes("--check")) {
  const problems = checkArt({ repoRoot, locales: site.locales, pal: palette(repoRoot), copy });
  if (problems.length) {
    console.error(problems.join("\n"));
    console.error(`\n${problems.length} problem(s) in the art of the README.`);
    process.exit(1);
  }
  console.log("The art of the README is in order.");
} else {
  drawAll();
}
