// Draws the pictures that are not screenshots of the app: the card that a link to the site shows (Open Graph, X, chat apps), one
// per language, 1200 x 630, in the colours of the logo and with the headline of the landing page; and the icons of the site,
// from the logo. It needs Chrome; the images are committed, so the build does not.
//
//   node site/brand.mjs                 draw the cards into site/static/og/ and the icons into site/static/
//   RANZIP_CHROME=/path/to/chrome node site/brand.mjs
//
// Redraw them when the headline, the logo or the fonts change.

import { spawnSync } from "node:child_process";
import { existsSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";
import { palette } from "./lib/palette.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repoRoot = join(here, "..");

const CANDIDATES = [
  process.env.RANZIP_CHROME,
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
  "C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe",
].filter(Boolean);

const escape = (s) => s.replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;");

/** The page that is photographed. `title` may hold *emphasis*. */
export function cardHtml({ pal, title, kicker, zh, fonts }) {
  const body = escape(title).replace(/\*([^*]+)\*/g, "<em>$1</em>");
  return `<!doctype html><html lang="${zh ? "zh-CN" : "en"}"><meta charset="utf-8"><style>
@font-face{font-family:Inter;src:url("${fonts.inter}");font-weight:100 900}
@font-face{font-family:"Instrument Serif";src:url("${fonts.serif}");font-style:italic}
${pal.css}
*{box-sizing:border-box;margin:0}
html,body{width:1200px;height:630px;overflow:hidden}
body{position:relative;color:#fff;font-family:${zh ? 'system-ui,"PingFang SC","Microsoft YaHei","Noto Sans CJK SC",sans-serif' : "Inter,system-ui,sans-serif"};
 background:radial-gradient(70% 70% at 92% 0%,var(--b6) 0%,transparent 62%),radial-gradient(80% 80% at 4% 4%,var(--b3) 0%,transparent 66%),linear-gradient(180deg,var(--b0) 0%,var(--b1) 55%,var(--ink0) 100%)}
.halo{position:absolute;right:-120px;top:-150px;width:760px;height:760px;border-radius:50%;background:radial-gradient(closest-side,rgb(255 226 236/.34),rgb(255 226 236/.08) 50%,transparent 72%)}
.flame{position:absolute;right:40px;top:50px;width:520px;height:520px}
.flame svg{width:100%;height:100%;fill:#fff;opacity:.14}
.brand{position:absolute;left:72px;top:64px;display:flex;align-items:center;gap:16px;font-size:30px;font-weight:600;letter-spacing:-.02em}
.brand svg{width:48px;height:48px}
h1{position:absolute;left:72px;right:300px;bottom:130px;font-size:${zh ? 76 : 70}px;line-height:${zh ? 1.2 : 1.04};font-weight:600;letter-spacing:${zh ? 0 : "-.04em"}}
h1 em{font-family:${zh ? "inherit" : '"Instrument Serif",serif'};font-style:${zh ? "normal" : "italic"};font-weight:${zh ? 600 : 400};color:var(--glow);font-size:${zh ? 1 : 1.07}em;letter-spacing:-.01em}
.foot{position:absolute;left:72px;right:72px;bottom:56px;display:flex;justify-content:space-between;font-size:26px;color:var(--text2)}
.foot b{font-weight:600;color:#fff}
</style>
<div class="halo"></div><div class="flame">${pal.flameSvg}</div>
<div class="brand">${pal.mark("og")}<span>Ranzip</span></div>
<h1>${body}</h1>
<div class="foot"><span>${escape(kicker)}</span><b>ranzip.com</b></div>`;
}

export function findChrome() {
  const chrome = CANDIDATES.find((c) => existsSync(c));
  if (!chrome) throw new Error("Chrome was not found. Set RANZIP_CHROME to its path.");
  return chrome;
}

/** Photograph a page of `width` x `height` into `target`. */
function shoot(chrome, tmp, html, name, target, width, height, extra = []) {
  const file = join(tmp, `${name}.html`);
  writeFileSync(file, html);
  const flags = ["--headless=new", "--disable-gpu", "--hide-scrollbars", "--allow-file-access-from-files", "--force-device-scale-factor=1", `--window-size=${width},${height}`, "--virtual-time-budget=4000", `--user-data-dir=${join(tmp, "profile")}`, ...extra, `--screenshot=${target}`, pathToFileURL(file).href];
  const r = spawnSync(chrome, flags, { stdio: "ignore", timeout: 60000 });
  if (r.status !== 0 || !existsSync(target)) throw new Error(`Chrome did not draw ${target}`);
  console.log(`drew ${target}`);
}

/** An .ico file that holds one PNG, which every browser reads. */
export function ico(png, size) {
  const head = Buffer.alloc(22);
  head.writeUInt16LE(1, 2); // type: icon
  head.writeUInt16LE(1, 4); // one image
  head[6] = size; head[7] = size;
  head.writeUInt16LE(1, 10); // colour planes
  head.writeUInt16LE(32, 12); // bits per pixel
  head.writeUInt32LE(png.length, 14);
  head.writeUInt32LE(22, 18);
  return Buffer.concat([head, png]);
}

export function drawAll() {
  const chrome = findChrome();
  const site = JSON.parse(readFileSync(join(here, "site.json"), "utf8"));
  const pal = palette(repoRoot);
  const out = join(here, "static", "og");
  mkdirSync(out, { recursive: true });
  const tmp = mkdtempSync(join(tmpdir(), "ranzip-brand-"));
  const fonts = { inter: pathToFileURL(join(here, "assets/fonts/inter.woff2")).href, serif: pathToFileURL(join(here, "assets/fonts/instrument-serif-italic.woff2")).href };
  try {
    for (const l of site.locales) {
      const t = JSON.parse(readFileSync(join(here, "i18n", `${l.code}.json`), "utf8"));
      const html = cardHtml({ pal, title: t.hero.title, kicker: t.footer.tagline, zh: l.lang.startsWith("zh"), fonts });
      shoot(chrome, tmp, html, l.code, join(out, `${l.code.toLowerCase()}.png`), 1200, 630);
    }
    // The icons: the tile of the logo as it is, on a clear background.
    const logo = pathToFileURL(join(repoRoot, "design/assets/Logos/ranzip-logo.svg")).href;
    for (const [name, size] of [["apple-touch-icon", 180], ["icon-192", 192], ["icon-512", 512], ["favicon-48", 48]]) {
      const html = `<!doctype html><style>html,body{margin:0;background:transparent}img{display:block;width:${size}px;height:${size}px}</style><img src="${logo}" alt="">`;
      shoot(chrome, tmp, html, name, join(here, "static", `${name}.png`), size, size, ["--default-background-color=00000000"]);
    }
    writeFileSync(join(here, "static", "favicon.ico"), ico(readFileSync(join(here, "static", "favicon-48.png")), 48));
    rmSync(join(here, "static", "favicon-48.png"));
  } finally {
    rmSync(tmp, { recursive: true, force: true });
  }
}

if (process.argv[1] === fileURLToPath(import.meta.url)) drawAll();
