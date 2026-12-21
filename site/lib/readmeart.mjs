// The art of the README: the hero, the journey, the approval, the closing band and the small icons. Everything here is pure: it
// takes the colours of the logo, the sentences of the site and the measured lines of text, and returns SVG. The measuring, which
// needs a browser, and the subsetting of the fonts live in ../readme-art.mjs. An SVG in a README can load nothing, so each one
// carries its fonts, and moves only with CSS that rests on its finished state.

import { createHash } from "node:crypto";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { DEMO_KEY, DEMO_VALUE, demoFingerprint } from "./demo.mjs";

export const ART_DIR = "docs/readme";

/** Bytes an SVG of the art may weigh, fonts and all. */
export const BUDGET = 140_000;

/** The faces an SVG may embed: which file of site/assets/fonts, and the axes it is fixed at. */
export const FACES = {
  display: { family: "rz-display", file: "inter", axes: { opsz: 32, wght: 600 } },
  text: { family: "rz-text", file: "inter", axes: { opsz: 14, wght: 400 } },
  strong: { family: "rz-strong", file: "inter", axes: { opsz: 14, wght: 600 } },
  serif: { family: "rz-serif", file: "instrument-serif-italic", axes: {} },
  mono: { family: "rz-mono", file: "jetbrains-mono", axes: { wght: 400 } },
};

const CJK = `system-ui,"PingFang SC","Microsoft YaHei","Noto Sans CJK SC",sans-serif`;
const isChinese = (lang) => lang.startsWith("zh");

/** The CSS font of a face in a language: Chinese is set in the fonts of the system, as the site does. */
export function fontFor(face, lang) {
  if (face === "mono") return { family: `rz-mono,${isChinese(lang) ? CJK : "monospace"}`, weight: 400, style: "normal" };
  if (isChinese(lang)) return { family: CJK, weight: face === "text" ? 400 : 600, style: "normal" };
  const fallback = face === "serif" ? "Georgia,serif" : "system-ui,sans-serif";
  return { family: `${FACES[face].family},${fallback}`, weight: 400, style: face === "serif" ? "italic" : "normal" };
}

/** A sentence with *emphasis* and `code` as [{ kind: "" | "em" | "code", text }]. */
export function parts(text) {
  return text
    .split(/(\*[^*]+\*|`[^`]+`)/)
    .filter(Boolean)
    .map((p) => (p.startsWith("*") && p.endsWith("*") ? { kind: "em", text: p.slice(1, -1) } : p.startsWith("`") && p.endsWith("`") ? { kind: "code", text: p.slice(1, -1) } : { kind: "", text: p }));
}

/** The face a part of a block is set in. */
export const faceOf = (block, kind) => (kind === "em" ? "serif" : kind === "code" ? "mono" : block.face);

/** The characters each face of these blocks has to draw: { face: "abc…" }. Chinese only embeds the mono face. */
export function glyphs(blocks, lang) {
  const found = {};
  for (const block of blocks) {
    for (const p of parts(block.text)) {
      const face = faceOf(block, p.kind);
      if (isChinese(lang) && face !== "mono") continue;
      const set = (found[face] ??= new Set([" "]));
      for (const c of block.upper ? p.text.toLocaleUpperCase(lang) : p.text) set.add(c);
    }
  }
  return Object.fromEntries(Object.entries(found).map(([face, set]) => [face, [...set].sort().join("")]));
}

export const xml = (s) => String(s).replace(/&/g, "&amp;").replace(/</g, "&lt;").replace(/>/g, "&gt;").replace(/"/g, "&quot;");
const plain = (s) => s.replace(/[*`]/g, "");

// ── What each piece says ──
// A block is text to be wrapped: { id, face, text, size, line, width, tracking?, align?, upper? }. Sizes are in SVG units.

const block = (id, face, text, size, line, width, more = {}) => ({ id, face, text, size, line, width, ...more });

export function blocksOf(piece, t, lang) {
  const zh = isChinese(lang);
  if (piece === "hero") {
    return [
      block("wordmark", "display", "Ranzip", 40, 48, 600, { tracking: -0.02 }),
      block("eyebrow", "mono", t.hero.eyebrow, 26, 34, 900, { tracking: 0.04 }),
      block("title", "display", t.hero.title, zh ? 92 : 104, zh ? 122 : 110, zh ? 1150 : 1180, { tracking: zh ? 0 : -0.045 }),
      block("domain", "mono", "ranzip.com", 26, 34, 500),
      block("systems", "mono", "macOS · Windows · Linux", 26, 34, 700),
    ];
  }
  if (piece === "journey") {
    return [
      block("kicker", "mono", t.journey.kicker, 22, 30, 1056, { tracking: zh ? 0.04 : 0.14, upper: true }),
      block("title", "display", t.journey.title, zh ? 54 : 60, zh ? 76 : 68, 1056, { tracking: zh ? 0 : -0.035 }),
      ...[1, 2, 3, 4, 5].map((n) => block(`s${n}`, "strong", t.journey[`s${n}`].title, 34, 46, 860, { tracking: zh ? 0 : -0.015 })),
    ];
  }
  if (piece === "approval") {
    const fp = demoFingerprint();
    return [
      block("tag", "mono", t.demo.tag, 20, 28, 920, { tracking: zh ? 0.04 : 0.1, upper: true }),
      block("title", "strong", t.demo.title, 34, 44, 760),
      block("wants", "text", t.demo.wants, 27, 40, 824),
      block("key", "mono", `${t.demo.key}  "${DEMO_KEY}"`, 23, 32, 760),
      block("label", "mono", t.demo.value, 21, 30, 760),
      block("value", "mono", DEMO_VALUE, 23, 32, 760),
      block("fingerprint", "text", `${t.demo.fingerprint}  \`${fp}…\``, 24, 34, 824),
      block("approve", "strong", t.demo.approve, 26, 34, 400),
      block("refuse", "strong", t.demo.refuse, 26, 34, 400),
      block("approved", "mono", t.demo.approved.replace("{fp}", `${fp}…`), 22, 34, 820),
      block("ran", "mono", t.demo.ran, 22, 34, 820),
      block("reused", "mono", t.demo.reused, 22, 34, 820),
    ];
  }
  if (piece === "footer") {
    return [
      block("title", "display", t.install.title, zh ? 66 : 74, zh ? 94 : 84, 1200, { tracking: zh ? 0 : -0.04, align: "center" }),
      block("tagline", "text", t.footer.tagline, 30, 42, 1200, { align: "center" }),
      block("domain", "strong", "ranzip.com", 30, 38, 400),
    ];
  }
  throw new Error(`no piece is called ${piece}`);
}

export const PIECES = ["hero", "journey", "approval", "footer"];

/** What the art was drawn from: it changes when the sentences, the sizes or the colours do, so a stale picture is noticed. */
export function sourceOf(piece, t, lang, colors) {
  return createHash("sha256").update(JSON.stringify([piece, blocksOf(piece, t, lang), colors])).digest("hex").slice(0, 16);
}

// ── Drawing ──

const lines = (layout, id) => layout[id].lines;
const height = (blocks, layout, id) => lines(layout, id).length * blocks[id].line;
const widest = (layout, id) => Math.max(...lines(layout, id).map((segments) => Math.max(...segments.map((s) => s.x + s.w)) - segments[0].x));

/** The lines of a measured block, its left edge at `x` and its top at `y`, one <text> per run. */
function write(ctx, id, x, y, { fill, fills = {}, delay, step = 0.08 } = {}) {
  const b = ctx.blocks[id];
  const m = ctx.layout[id];
  return m.lines
    .map((segments, i) => {
      const baseline = y + m.baseline + i * b.line;
      const drawn = segments
        .map((s) => {
          const face = faceOf(b, s.kind);
          const font = fontFor(face, ctx.lang);
          const size = s.kind === "em" && !isChinese(ctx.lang) ? b.size * 1.07 : s.kind === "code" ? b.size * 0.92 : b.size;
          const text = b.upper ? s.text.toLocaleUpperCase(ctx.lang) : s.text;
          const color = s.kind === "em" ? ctx.c.glow : (fills[s.kind] ?? fill ?? ctx.c.text);
          const spacing = b.tracking ? ` letter-spacing="${(b.tracking * size).toFixed(2)}"` : "";
          const pill = s.kind === "code" ? `<rect x="${(x + s.x - 4).toFixed(1)}" y="${(baseline - size * 0.98).toFixed(1)}" width="${(s.w + 8).toFixed(1)}" height="${(size * 1.34).toFixed(1)}" rx="8" fill="${ctx.c.text}" fill-opacity=".09"/>` : "";
          return `${pill}<text x="${(x + s.x).toFixed(1)}" y="${baseline.toFixed(1)}" textLength="${s.w.toFixed(1)}" lengthAdjust="spacingAndGlyphs" font-family='${font.family}' font-weight="${font.weight}" font-style="${font.style}" font-size="${size.toFixed(1)}" fill="${color}"${spacing}>${xml(text)}</text>`;
        })
        .join("");
      return delay === undefined ? drawn : `<g class="rise" style="animation-delay:${(delay + i * step).toFixed(2)}s">${drawn}</g>`;
    })
    .join("\n");
}

const EASE = "cubic-bezier(.2,.7,.2,1)";
const RISE = `.rise{animation:rise .6s ${EASE} both}@keyframes rise{from{opacity:0;transform:translateY(10px)}}`;
const STILL = "@media (prefers-reduced-motion:reduce){*{animation:none!important}}";

function faceCss(fonts) {
  return Object.entries(fonts)
    .map(([face, data]) => `@font-face{font-family:${FACES[face].family};src:url(data:font/woff2;base64,${data}) format("woff2")${face === "serif" ? ";font-style:italic" : ""}}`)
    .join("");
}

/** The document around a drawing: its name and description for a screen reader, its styles, and the stamp of its sources. */
function svg({ width, height: h, title, desc, css = "", fonts = {}, source, body }) {
  const motion = /animation:/.test(css) ? STILL : "";
  return `<svg xmlns="http://www.w3.org/2000/svg" width="${width}" height="${h}" viewBox="0 0 ${width} ${h}" role="img" aria-labelledby="t d" data-source="${source}">
<title id="t">${xml(title)}</title>
<desc id="d">${xml(desc)}</desc>
<style>${faceCss(fonts)}text{text-rendering:geometricPrecision}${css}${motion}</style>
${body}
</svg>
`;
}

/** The night of the site: its gradient, the halo of light at the top right and the flame behind it all. */
function night(ctx, width, h, { flame = true, radius = 28, breathe = false } = {}) {
  const c = ctx.c;
  return `<defs>
<linearGradient id="bg" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c.b0}"/><stop offset=".55" stop-color="${c.b1}"/><stop offset="1" stop-color="${c.ink0}"/></linearGradient>
<radialGradient id="rose" gradientUnits="userSpaceOnUse" cx="${width * 0.93}" cy="0" r="${width * 0.6}"><stop offset="0" stop-color="${c.b6}"/><stop offset="1" stop-color="${c.b6}" stop-opacity="0"/></radialGradient>
<radialGradient id="plum" gradientUnits="userSpaceOnUse" cx="${width * 0.05}" cy="0" r="${width * 0.62}"><stop offset="0" stop-color="${c.b3}"/><stop offset="1" stop-color="${c.b3}" stop-opacity="0"/></radialGradient>
<radialGradient id="halo"><stop offset="0" stop-color="${c.text2}" stop-opacity=".34"/><stop offset=".5" stop-color="${c.text2}" stop-opacity=".09"/><stop offset=".72" stop-color="${c.text2}" stop-opacity="0"/></radialGradient>
<clipPath id="frame"><rect width="${width}" height="${h}" rx="${radius}"/></clipPath>
</defs>
<g clip-path="url(#frame)">
<rect width="${width}" height="${h}" fill="url(#bg)"/><rect width="${width}" height="${h}" fill="url(#plum)"/><rect width="${width}" height="${h}" fill="url(#rose)"/>
<circle${breathe ? ' class="halo"' : ""} cx="${width * 0.85}" cy="${h * 0.1}" r="${width * 0.3}" fill="url(#halo)"/>
${flame ? `<g transform="translate(${width - 620},30) scale(.64)"><path class="flame" d="${ctx.flame}" fill="${c.text}" fill-opacity=".13"/></g>` : ""}
</g>
<rect x=".5" y=".5" width="${width - 1}" height="${h - 1}" rx="${radius}" fill="none" stroke="${c.text}" stroke-opacity=".12"/>`;
}

const mark = (ctx, x, y, size) => `<g transform="translate(${x},${y}) scale(${size / 1024})">${ctx.markInner}</g>`;

function hero(ctx) {
  const W = 1600;
  const H = 720;
  const c = ctx.c;
  const titleTop = 610 - height(ctx.blocks, ctx.layout, "title");
  const eyebrowTop = titleTop - 82;
  const pill = widest(ctx.layout, "eyebrow") + 92;
  const systems = widest(ctx.layout, "systems");
  const body = `${night(ctx, W, H, { breathe: true })}
${mark(ctx, 96, 64, 72)}
${write(ctx, "wordmark", 190, 76)}
<g class="rise"><rect x="96" y="${eyebrowTop}" width="${pill.toFixed(1)}" height="58" rx="29" fill="${c.text}" fill-opacity=".06" stroke="${c.text}" stroke-opacity=".16"/>
<circle cx="126" cy="${eyebrowTop + 29}" r="6" fill="${c.text2}"/>
${write(ctx, "eyebrow", 150, eyebrowTop + 12, { fill: c.text2 })}</g>
${write(ctx, "title", 96, titleTop, { delay: 0.1 })}
<rect x="96" y="636" width="${W - 192}" height="1" fill="${c.text}" fill-opacity=".14"/>
${write(ctx, "domain", 96, 660)}
${write(ctx, "systems", W - 96 - systems, 660, { fill: c.text2 })}`;
  const css = `${RISE}.halo{animation:halo 9s ease-in-out infinite alternate}@keyframes halo{from{opacity:.7}}.flame{animation:flame 8s ease-in-out infinite alternate}@keyframes flame{from{fill-opacity:.09}to{fill-opacity:.17}}`;
  return { width: W, height: H, css, body, title: `Ranzip: ${plain(ctx.t.hero.title)}`, desc: ctx.t.hero.lead };
}

function journey(ctx) {
  const W = 1200;
  const c = ctx.c;
  const kickerTop = 64;
  const titleTop = kickerTop + 56;
  let y = titleTop + height(ctx.blocks, ctx.layout, "title") + 52;
  const rows = [1, 2, 3, 4, 5].map((n) => {
    const h = Math.max(104, height(ctx.blocks, ctx.layout, `s${n}`) + 48);
    const row = { n, top: y, mid: y + h / 2, h };
    y += h;
    return row;
  });
  const H = Math.round(y + 56);
  const length = rows[4].mid - rows[0].mid;
  const steps = rows
    .map(({ n, top, mid, h }, i) => {
      const last = n === 4;
      const textTop = mid - height(ctx.blocks, ctx.layout, `s${n}`) / 2;
      return `<g class="rise" style="animation-delay:${(0.25 + i * 0.16).toFixed(2)}s">
${n < 5 ? `<rect x="176" y="${top + h - 0.5}" width="${W - 248}" height="1" fill="${c.text}" fill-opacity=".1"/>` : ""}
<circle cx="112" cy="${mid}" r="32" fill="${last ? c.text : c.ink2}" stroke="${last ? c.text : c.accent}" stroke-width="2"/>
<text x="112" y="${mid + 9}" text-anchor="middle" font-family='rz-mono,monospace' font-size="26" fill="${last ? c.ink0 : c.text}">${n}</text>
${write(ctx, `s${n}`, 176, textTop)}</g>`;
    })
    .join("\n");
  const body = `<defs><linearGradient id="path" gradientUnits="userSpaceOnUse" x1="0" y1="${rows[0].mid}" x2="0" y2="${rows[4].mid}"><stop offset="0" stop-color="${c.b6}"/><stop offset="1" stop-color="${c.text}"/></linearGradient></defs>
<rect x=".5" y=".5" width="${W - 1}" height="${H - 1}" rx="28" fill="${c.ink1}" stroke="${c.text}" stroke-opacity=".12"/>
<rect x="72" y="${kickerTop + 14}" width="30" height="1.5" fill="${c.accent}"/>
${write(ctx, "kicker", 118, kickerTop, { fill: c.accent })}
${write(ctx, "title", 72, titleTop)}
<path class="draw" d="M112 ${rows[0].mid}V${rows[4].mid}" stroke="url(#path)" stroke-width="2.5" fill="none" stroke-dasharray="${length}"/>
${steps}`;
  // The digits of the steps are drawn by the mono face.
  const css = `${RISE}.draw{animation:draw 1.1s ${EASE} .25s both}@keyframes draw{from{stroke-dashoffset:${length}}}`;
  return { width: W, height: H, css, body, title: plain(ctx.t.journey.title), desc: [1, 2, 3, 4, 5].map((n) => `${n}. ${ctx.t.journey[`s${n}`].title}`).join(" ") };
}

function approval(ctx) {
  const W = 1000;
  const c = ctx.c;
  const h = (id) => height(ctx.blocks, ctx.layout, id);
  const cardTop = 96;
  const headTop = cardTop + 30;
  const wantsTop = headTop + 70;
  const argsTop = wantsTop + h("wants") + 20;
  const keyTop = argsTop + 20;
  const labelTop = keyTop + h("key") + 10;
  const inputTop = labelTop + h("label") + 6;
  const argsH = inputTop + 58 + 20 - argsTop;
  const fpTop = argsTop + argsH + 22;
  const buttonsTop = fpTop + h("fingerprint") + 26;
  const cardH = buttonsTop + 62 + 34 - cardTop;
  const logTop = cardTop + cardH + 20;
  const logRows = ["approved", "ran", "reused"];
  const logH = logRows.reduce((sum, id) => sum + h(id) + 8, 0) + 36;
  const H = Math.round(logTop + logH + 40);
  const approveW = widest(ctx.layout, "approve") + 72;
  const refuseW = widest(ctx.layout, "refuse") + 72;
  let y = logTop + 20;
  const colors = { approved: c.yes, ran: c.text, reused: c.no };
  const delays = { approved: 1.7, ran: 2.4, reused: 3.3 };
  const log = logRows
    .map((id) => {
      const top = y;
      y += h(id) + 8;
      return `<g class="rise" style="animation-delay:${delays[id]}s"><text x="80" y="${(top + ctx.layout[id].baseline).toFixed(1)}" font-family='rz-mono,monospace' font-size="22" fill="${c.text2}">›</text>
${write(ctx, id, 108, top, { fill: colors[id] })}</g>`;
    })
    .join("\n");
  const body = `<defs><linearGradient id="card" x1="0" y1="0" x2="0" y2="1"><stop offset="0" stop-color="${c.ink3}"/><stop offset="1" stop-color="${c.ink2}"/></linearGradient></defs>
<rect x=".5" y=".5" width="${W - 1}" height="${H - 1}" rx="28" fill="${c.ink0}" stroke="${c.text}" stroke-opacity=".12"/>
${write(ctx, "tag", 40, 42, { fill: c.text2 })}
<g class="rise">
<rect x="40" y="${cardTop}" width="920" height="${cardH}" rx="22" fill="url(#card)" stroke="${c.amber}" stroke-opacity=".45"/>
<path transform="translate(80,${headTop + 4}) scale(1.5)" d="M12 3l8 3v6c0 4.5-3.2 7.9-8 9-4.8-1.1-8-4.5-8-9V6z" fill="none" stroke="${c.amber}" stroke-width="1.7" stroke-linejoin="round"/>
${write(ctx, "title", 130, headTop, { fill: c.amber })}
${write(ctx, "wants", 80, wantsTop)}
<rect x="80" y="${argsTop}" width="840" height="${argsH}" rx="14" fill="${c.ink0}" fill-opacity=".7" stroke="${c.text}" stroke-opacity=".12"/>
${write(ctx, "key", 104, keyTop, { fill: c.text2 })}
${write(ctx, "label", 104, labelTop, { fill: c.text2 })}
<rect x="104" y="${inputTop}" width="792" height="54" rx="10" fill="${c.text}" fill-opacity=".05" stroke="${c.text}" stroke-opacity=".25"/>
${write(ctx, "value", 122, inputTop + 11, { fill: c.glow })}
${write(ctx, "fingerprint", 80, fpTop, { fill: c.text2, fills: { code: c.text } })}
<g class="press"><rect x="80" y="${buttonsTop}" width="${approveW.toFixed(1)}" height="62" rx="31" fill="${c.text}"/>
${write(ctx, "approve", 116, buttonsTop + 14, { fill: c.ink0 })}</g>
<rect x="${(96 + approveW).toFixed(1)}" y="${buttonsTop}" width="${refuseW.toFixed(1)}" height="62" rx="31" fill="none" stroke="${c.text}" stroke-opacity=".3"/>
${write(ctx, "refuse", 132 + approveW, buttonsTop + 14)}
</g>
<rect x="40" y="${logTop}" width="920" height="${logH}" rx="16" fill="${c.ink1}" stroke="${c.text}" stroke-opacity=".12"/>
${log}`;
  const css = `${RISE}.press{transform-box:fill-box;transform-origin:center;animation:press .32s ${EASE} 1.35s}@keyframes press{50%{transform:scale(.96)}}`;
  return { width: W, height: H, css, body, title: ctx.t.demo.title, desc: plain([ctx.t.demo.wants, ctx.t.demo.approve, ctx.t.demo.reused].join(" ")) };
}

function footer(ctx) {
  const W = 1600;
  const c = ctx.c;
  const titleTop = 150;
  const taglineTop = titleTop + height(ctx.blocks, ctx.layout, "title") + 22;
  const buttonTop = taglineTop + height(ctx.blocks, ctx.layout, "tagline") + 38;
  const H = Math.round(buttonTop + 68 + 72);
  const domain = widest(ctx.layout, "domain");
  const buttonW = domain + 96;
  const body = `${night(ctx, W, H, { flame: false })}
${mark(ctx, W / 2 - 38, 46, 76)}
${write(ctx, "title", (W - 1200) / 2, titleTop)}
${write(ctx, "tagline", (W - 1200) / 2, taglineTop, { fill: c.text2 })}
<rect x="${((W - buttonW) / 2).toFixed(1)}" y="${buttonTop}" width="${buttonW.toFixed(1)}" height="68" rx="34" fill="${c.text}"/>
${write(ctx, "domain", (W - domain) / 2, buttonTop + 15, { fill: c.ink0 })}`;
  return { width: W, height: H, body, title: plain(ctx.t.install.title), desc: ctx.t.footer.tagline };
}

const DRAW = { hero, journey, approval, footer };

/** What is inside the <svg> of the logo, with a gradient id of its own, ready to be placed with a transform. */
export const markInner = (logo) => logo.replace(/^[\s\S]*?<svg[^>]*>/, "").replace(/<\/svg>\s*$/, "").replace('id="g"', 'id="mark"').replace("url(#g)", "url(#mark)");

/**
 * One piece in one language. `layout` is { blockId: { baseline, lines: [[{ x, w, text, kind }]] } } and `fonts` is
 * { face: base64 woff2 }; `pal` is what palette() returns.
 */
export function draw(piece, { pal, t, lang, layout, fonts = {} }) {
  const blocks = Object.fromEntries(blocksOf(piece, t, lang).map((b) => [b.id, b]));
  const drawn = DRAW[piece]({ c: pal.colors, t, lang, layout, blocks, flame: pal.flame, markInner: markInner(pal.svg) });
  return svg({ ...drawn, fonts, source: sourceOf(piece, t, lang, pal.colors) });
}

// ── The icons: a tile of the gradient of the mark with a white line drawing ──

export const ICONS = {
  see: "M2 12s3.6-6.5 10-6.5S22 12 22 12s-3.600 6.500-10 6.500S2 12 2 12zM12 15a3 3 0 100-6 3 3 0 000 6z",
  act: "M13 3L5 13.5h6L10.500 21 19 10.500h-6z",
  approve: "M12 3l8 3v6c0 4.5-3.2 7.9-8 9-4.8-1.1-8-4.5-8-9V6zM8.5 12l2.5 2.5 4.5-5",
  agents: "M9 11a3.5 3.5 0 100-7 3.5 3.5 0 000 7zM2.5 20c0-3.6 2.9-6 6.5-6s6.5 2.4 6.5 6M16 4.3a3.5 3.5 0 010 6.4M18 14.4c2.1.8 3.5 2.8 3.5 5.6",
  work: "M6 7.5a2.25 2.25 0 100-4.5 2.25 2.25 0 000 4.5zM6 21a2.25 2.25 0 100-4.500A2.25 2.25 0 006 21zM18 10a2.25 2.25 0 100-4.500 2.25 2.25 0 000 4.500zM6 7.500v9M18 10c0 3.500-3 4.500-7 4.500-2.500 0-5 .500-5 2",
  memory: "M12 3l9 4.500-9 4.500-9-4.500zM3 12l9 4.500 9-4.500M3 16.500L12 21l9-4.500",
  platform: "M4 5h16v11H4zM9 20h6M12 16v4",
};

export function icon(name, pal) {
  const gradient = pal.svg.match(/<linearGradient[\s\S]*?<\/linearGradient>/)[0].replace('id="g"', `id="tile-${name}"`);
  return `<svg xmlns="http://www.w3.org/2000/svg" width="96" height="96" viewBox="0 0 1024 1024" role="img" aria-labelledby="t">
<title id="t">${name}</title>
<defs>${gradient}</defs>
<rect width="1024" height="1024" rx="229" fill="url(#tile-${name})"/>
<path transform="translate(212,212) scale(25)" d="${ICONS[name]}" fill="none" stroke="${pal.colors.text}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round"/>
</svg>
`;
}

// ── What is committed ──

export const fileOf = (piece, locale) => `${piece}-${locale.code.toLowerCase()}.svg`;
export const readmeOf = (locale) => (locale.code === "en" ? "README.md" : `README.${locale.code}.md`);

/** Every file the art is made of. */
export const expected = (locales) => [...locales.flatMap((l) => PIECES.map((p) => fileOf(p, l))), ...Object.keys(ICONS).map((n) => `icon-${n}.svg`)].sort();

/** Tags that are opened and not closed, or closed and not opened. */
export function unbalanced(text) {
  const open = [];
  for (const [, closing, name, selfClosing] of text.replace(/<style>[\s\S]*?<\/style>/g, "<style></style>").matchAll(/<(\/?)([A-Za-z][\w:-]*)(?:\s(?:"[^"]*"|'[^']*'|[^'">/]|\/(?!>))*)?(\/?)>/g)) {
    if (selfClosing) continue;
    if (!closing) open.push(name);
    else if (open.pop() !== name) return [name];
  }
  return open;
}

/** What is wrong with one SVG of the art. */
export function svgProblems(name, text) {
  const problems = [];
  const bad = (m) => problems.push(`${ART_DIR}/${name}: ${m}`);
  if (!text.startsWith("<svg ")) bad("does not start with <svg");
  if (unbalanced(text).length) bad(`tags that do not match: ${unbalanced(text).join(", ")}`);
  if (/[<\s]script[\s>]/i.test(text) || /\son[a-z]+=/i.test(text)) bad("holds a script or a handler");
  if (/(?:href|src)=["'](?!#)/.test(text) || /url\(\s*["']?(?!#|data:font\/woff2)/.test(text)) bad("points outside itself");
  if (!text.includes('role="img"')) bad('has no role="img"');
  if (!/<title id="t">[^<]+<\/title>/.test(text)) bad("has no title");
  const ids = [...text.matchAll(/\sid="([^"]+)"/g)].map((m) => m[1]);
  if (new Set(ids).size !== ids.length) bad("repeats an id");
  if (/animation:(?!none)/.test(text) && !text.includes("prefers-reduced-motion")) bad("moves and does not honour reduced motion");
  if (Buffer.byteLength(text) > BUDGET) bad(`weighs ${Buffer.byteLength(text)} bytes, over ${BUDGET}`);
  return problems;
}

/** What is wrong with the committed art: missing or left-over files, broken or stale SVGs, a README that does not show its own. */
export function checkArt({ repoRoot, locales, pal, copy }) {
  const dir = join(repoRoot, ART_DIR);
  const problems = [];
  const present = existsSync(dir) ? readdirSync(dir).filter((n) => !n.startsWith(".")).sort() : [];
  const wanted = expected(locales);
  for (const name of wanted) if (!present.includes(name)) problems.push(`${ART_DIR}/${name}: missing, run node site/readme-art.mjs`);
  for (const name of present) if (!wanted.includes(name)) problems.push(`${ART_DIR}/${name}: not part of the art, delete it`);
  for (const name of present.filter((n) => wanted.includes(n))) problems.push(...svgProblems(name, readFileSync(join(dir, name), "utf8")));
  for (const locale of locales) {
    for (const piece of PIECES) {
      const path = join(dir, fileOf(piece, locale));
      if (!existsSync(path)) continue;
      const stamp = /data-source="([0-9a-f]+)"/.exec(readFileSync(path, "utf8"))?.[1];
      if (stamp !== sourceOf(piece, copy[locale.code], locale.lang, pal.colors)) problems.push(`${ART_DIR}/${fileOf(piece, locale)}: drawn from other sentences or colours, run node site/readme-art.mjs`);
    }
    const readme = join(repoRoot, readmeOf(locale));
    if (!existsSync(readme)) continue;
    const text = readFileSync(readme, "utf8");
    for (const piece of PIECES) if (!text.includes(`${ART_DIR}/${fileOf(piece, locale)}`)) problems.push(`${readmeOf(locale)}: does not show ${ART_DIR}/${fileOf(piece, locale)}`);
  }
  return problems;
}
