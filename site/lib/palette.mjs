// The colours of the website come from the logo: its seven gradient stops are read from design/assets/Logos/ranzip-logo.svg and
// every other colour is derived from them, so changing the mark changes the site. The pairs of text and background the pages use
// are measured here, and one that falls under its ratio is a problem the build reports.

import { readFileSync } from "node:fs";
import { join } from "node:path";

const toRgb = (hex) => {
  const h = hex.replace("#", "");
  return [0, 2, 4].map((i) => parseInt(h.slice(i, i + 2), 16));
};
const toHex = (rgb) => "#" + rgb.map((v) => Math.round(Math.min(255, Math.max(0, v))).toString(16).padStart(2, "0")).join("");

/** `a` with `amount` (0 to 1) of `b` mixed in, in sRGB. */
export const mix = (a, b, amount) => {
  const [x, y] = [toRgb(a), toRgb(b)];
  return toHex(x.map((v, i) => v + (y[i] - v) * amount));
};

const channel = (v) => {
  const s = v / 255;
  return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
};
export const luminance = (hex) => {
  const [r, g, b] = toRgb(hex).map(channel);
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
};
/** The WCAG contrast ratio of two colours, from 1 to 21. */
export const contrast = (a, b) => {
  const [hi, lo] = [luminance(a), luminance(b)].sort((x, y) => y - x);
  return (hi + 0.05) / (lo + 0.05);
};

/** The gradient stops of the mark, in order: [{ offset, color }]. */
export function logoStops(svg) {
  const stops = [...svg.matchAll(/<stop offset="([\d.]+)" stop-color="(#[0-9a-fA-F]{6})"\/>/g)].map((m) => ({ offset: Number(m[1]), color: m[2].toLowerCase() }));
  if (stops.length < 3) throw new Error("the logo has no gradient stops to take the colours from");
  return stops;
}

/** The flame of the mark: its path data. */
export function logoFlame(svg) {
  const m = /<path fill="#fff" d="([^"]+)"\/>/.exec(svg);
  if (!m) throw new Error("the logo has no white flame path");
  return m[1];
}

const WHITE = "#ffffff";
const BLACK = "#000000";

/** The palette: { colors: { name: hex }, css, flame, problems }. */
export function palette(repoRoot) {
  const svg = readFileSync(join(repoRoot, "design/assets/Logos/ranzip-logo.svg"), "utf8");
  const stops = logoStops(svg);
  const colors = {};
  stops.forEach((s, i) => (colors[`b${i}`] = s.color));
  const first = stops[0].color;
  const last = stops.at(-1).color;
  Object.assign(colors, {
    ink0: mix(first, BLACK, 0.72), // the page
    ink1: mix(first, BLACK, 0.56), // a band
    ink2: mix(first, BLACK, 0.4), // a raised surface
    ink3: mix(first, BLACK, 0.26), // a surface under the pointer
    text: WHITE,
    text2: mix(WHITE, last, 0.3), // secondary text: light rose
    glow: mix(WHITE, last, 0.18), // the italic word
    dim: mix(mix(WHITE, last, 0.3), first, 0.45), // text of a step that is not the one in view: quieter, still readable
    accent: mix(last, WHITE, 0.36), // links and marks that must be read on the dark
    // The colours of the states in the demo of an approval: the warning of the app, a yes and a no.
    amber: "#f0cc62",
    yes: "#8fe3b8",
    no: "#ffa3b5",
    // The reading theme of the documentation: paper tinted by the first colour of the mark, its text, and the deep end of the mark for links.
    paper: mix(WHITE, first, 0.035),
    paper2: mix(WHITE, first, 0.075),
    paperLine: mix(WHITE, first, 0.16),
    paperText: mix(first, BLACK, 0.62),
    paperText2: mix(first, WHITE, 0.22),
    paperAccent: stops[4].color,
    paperString: "#0f4f32",
    paperNumber: "#6b3705",
  });
  const css = `:root{${Object.entries(colors).map(([k, v]) => `--${k}:${v}`).join(";")}}`;

  // What is measured: [foreground, background, the least ratio]. The hero's text sits on the dark end of the gradient only.
  const surfaces = ["ink0", "ink1", "ink2", "ink3"];
  const pairs = [
    ...surfaces.flatMap((s) => [["text", s, 7], ["text2", s, 4.5], ["accent", s, 4.5], ["glow", s, 4.5], ["amber", s, 7], ["yes", s, 7], ["no", s, 7]]),
    ["dim", "ink0", 4.5], ["dim", "ink1", 4.5], // only the journey, on a band, uses it
    ...["paper", "paper2"].flatMap((s) => [["paperText", s, 10], ["paperText2", s, 4.5], ["paperAccent", s, 7], ["paperString", s, 7], ["paperNumber", s, 7]]),
    ...["b0", "b1", "b2", "b3", "b4"].map((b) => ["text2", b, 4.5]),
    ...stops.map((_, i) => ["text", `b${i}`, 4.5]),
    ["ink0", "text", 7], // the dark label of the white button
  ];
  const problems = pairs
    .map(([fg, bg, least]) => ({ fg, bg, least, ratio: contrast(colors[fg], colors[bg]) }))
    .filter((p) => p.ratio < p.least)
    .map((p) => `colours: ${p.fg} on ${p.bg} is ${p.ratio.toFixed(2)}:1, under ${p.least}:1`);
  const flame = logoFlame(svg);
  // The mark as inline SVG. Its gradient needs an id of its own for each copy on a page.
  const mark = (id) => svg.replace('id="g"', `id="${id}"`).replace("url(#g)", `url(#${id})`).replace("<svg ", '<svg aria-hidden="true" focusable="false" ');
  const flameSvg = `<svg viewBox="0 0 1024 1024" aria-hidden="true" focusable="false"><path d="${flame}"/></svg>`;
  return { colors, css, flame, mark, flameSvg, svg, problems };
}
