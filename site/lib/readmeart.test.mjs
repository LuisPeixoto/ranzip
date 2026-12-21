import assert from "node:assert/strict";
import { cpSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { palette } from "./palette.mjs";
import { ART_DIR, ICONS, PIECES, blocksOf, checkArt, draw, expected, fileOf, glyphs, icon, parts, sourceOf, svgProblems, unbalanced } from "./readmeart.mjs";

const here = dirname(fileURLToPath(import.meta.url));
const repo = join(here, "../..");
const pal = palette(repo);
const site = JSON.parse(readFileSync(join(here, "../site.json"), "utf8"));
const copy = Object.fromEntries(site.locales.map((l) => [l.code, JSON.parse(readFileSync(join(here, "../i18n", `${l.code}.json`), "utf8"))]));

// A layout as Chrome would give it, one line a block, each part one run of ten units a character.
const layoutFor = (piece, t, lang) =>
  Object.fromEntries(
    blocksOf(piece, t, lang).map((b) => {
      let x = 0;
      const runs = parts(b.text).map((p) => ({ kind: p.kind, text: p.text, x: (x += p.text.length * 10) - p.text.length * 10, w: p.text.length * 10 }));
      return [b.id, { baseline: b.size, lines: [runs] }];
    }),
  );

const drawn = (piece, locale) => draw(piece, { pal, t: copy[locale.code], lang: locale.lang, layout: layoutFor(piece, copy[locale.code], locale.lang) });

test("a sentence splits into plain, emphasised and code runs", () => {
  assert.deepEqual(parts("It *does* use `notes.put` now"), [
    { kind: "", text: "It " },
    { kind: "em", text: "does" },
    { kind: "", text: " use " },
    { kind: "code", text: "notes.put" },
    { kind: "", text: " now" },
  ]);
});

test("each face is asked for the characters it draws, and Chinese embeds only the mono face", () => {
  const blocks = [{ id: "a", face: "display", text: "ab *c* `d`" }];
  assert.deepEqual(glyphs(blocks, "en"), { display: " ab", serif: " c", mono: " d" });
  assert.deepEqual(glyphs(blocks, "zh-CN"), { mono: " d" });
});

test("every piece of every language is a sound SVG with no reference outside itself", () => {
  for (const locale of site.locales) {
    for (const piece of PIECES) {
      const svg = drawn(piece, locale);
      assert.deepEqual(svgProblems(fileOf(piece, locale), svg), [], `${piece} ${locale.code}`);
    }
  }
});

test("the sentences of a language reach the drawing", () => {
  const pt = site.locales.find((l) => l.code === "pt-BR");
  assert.ok(drawn("approval", pt).includes("Aprovação necessária"));
  assert.ok(drawn("journey", pt).includes("Ele desenha as telas"));
});

test("a drawing that moves rests when motion is reduced, and a still one does not mention it", () => {
  const en = site.locales[0];
  for (const piece of ["hero", "journey", "approval"]) assert.match(drawn(piece, en), /prefers-reduced-motion:reduce\)\{\*\{animation:none!important/);
  assert.doesNotMatch(drawn("footer", en), /animation|reduced-motion/);
});

test("the stamp changes with the sentences and with the colours", () => {
  const t = copy.en;
  const before = sourceOf("hero", t, "en", pal.colors);
  assert.notEqual(before, sourceOf("hero", { ...t, hero: { ...t.hero, title: "Other" } }, "en", pal.colors));
  assert.notEqual(before, sourceOf("hero", t, "en", { ...pal.colors, b0: "#000000" }));
  assert.equal(before, sourceOf("hero", t, "en", { ...pal.colors }));
});

test("every icon is sound and has a gradient of its own", () => {
  for (const name of Object.keys(ICONS)) {
    const svg = icon(name, pal);
    assert.deepEqual(svgProblems(`icon-${name}.svg`, svg), []);
    assert.ok(svg.includes(`id="tile-${name}"`));
  }
});

test("an SVG that loads, scripts, repeats an id, moves without rest or is too heavy is refused", () => {
  const good = '<svg xmlns="x" role="img"><title id="t">x</title></svg>';
  assert.deepEqual(svgProblems("x.svg", good), []);
  const has = (svg, part) => assert.ok(svgProblems("x.svg", svg).some((p) => p.includes(part)), `${part}: ${svgProblems("x.svg", svg)}`);
  has(good.replace("</svg>", '<image href="https://x.test/a.png"/></svg>'), "points outside");
  has(good.replace("</svg>", "<style>a{fill:url(https://x.test/a)}</style></svg>"), "points outside");
  has(good.replace("</svg>", "<script></script></svg>"), "script");
  has(good.replace("</svg>", '<g id="t"></g></svg>'), "repeats an id");
  has(good.replace("</svg>", "<style>.a{animation:x 1s}</style></svg>"), "reduced motion");
  has(good.replace("</svg>", "<g></svg>"), "do not match");
  has(good.replace(' role="img"', ""), 'role="img"');
  has(good.replace('<title id="t">x</title>', ""), "no title");
  has(good.replace("</svg>", `${" ".repeat(200_000)}</svg>`), "over");
  assert.deepEqual(unbalanced('<a><b c="/>"/><d></d></a>'), []);
});

test("the committed art is checked: a missing piece, a left-over file, a stale drawing and a README that does not show it", () => {
  const root = mkdtempSync(join(tmpdir(), "ranzip-art-"));
  try {
    mkdirSync(join(root, ART_DIR), { recursive: true });
    const en = [site.locales[0]];
    const problems = () => checkArt({ repoRoot: root, locales: en, pal, copy });
    assert.equal(problems().length, expected(en).length, "nothing drawn yet");
    for (const piece of PIECES) writeFileSync(join(root, ART_DIR, fileOf(piece, en[0])), drawn(piece, en[0]));
    for (const name of Object.keys(ICONS)) writeFileSync(join(root, ART_DIR, `icon-${name}.svg`), icon(name, pal));
    writeFileSync(join(root, "README.md"), PIECES.map((p) => `![x](${ART_DIR}/${fileOf(p, en[0])})`).join("\n"));
    assert.deepEqual(problems(), []);
    cpSync(join(root, ART_DIR, "icon-see.svg"), join(root, ART_DIR, "old.svg"));
    assert.match(problems().join("\n"), /old\.svg: not part of the art/);
    rmSync(join(root, ART_DIR, "old.svg"));
    const hero = join(root, ART_DIR, "hero-en.svg");
    writeFileSync(hero, readFileSync(hero, "utf8").replace(/data-source="[0-9a-f]+"/, 'data-source="0000000000000000"'));
    assert.match(problems().join("\n"), /hero-en\.svg: drawn from other sentences/);
    writeFileSync(join(root, "README.md"), "# nothing");
    assert.match(problems().join("\n"), /does not show docs\/readme\/journey-en\.svg/);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});
