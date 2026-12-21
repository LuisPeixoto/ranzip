# The website

The website at <https://ranzip.com> is the landing page of Ranzip and its documentation. It is a static site built from this
repository with a small program that has no dependencies, and published with GitHub Pages. Nothing on it phones home: no
analytics, no third-party fonts or scripts.

## What is on it

- **The landing page** in four languages: English at the root, and Portuguese (Brasil), Spanish and Simplified Chinese under
  `/pt-br/`, `/es/` and `/zh-cn/`. It tells what Ranzip is, how a work goes from a sentence to a delivered branch, how an approval
  is bound to a call (with a demonstration you can try, which runs nothing), the agents, the models, how a work is verified and
  how to install it.
- **The guides** of [docs/](.) as pages at `/docs/<guide>/`, written from the same Markdown files you read on GitHub. Each page
  has a table of contents, the previous and next guide, a link to edit it, and a search over all the guides that runs in the
  browser. A page can be read on a light background; the choice is kept in the browser.
- **Numbers that are counted** when the site is built, from the repository: the releases (git tags), the guides, the ready-made
  agents and the languages. The download buttons name the installers of the version in `Cargo.toml`.

The guides are written in English, and they stay English on every language of the site for now. A page such as
`/pt-br/docs/work/` shows the English guide inside a translated frame (menus, search, labels) with a notice, and names the
English page as its canonical address, so a search engine does not index the same text four times. Translating the guides is
tracked in [#198](https://github.com/LuisPeixoto/ranzip/issues/198).

## Build and check

You need Node.js 22 or newer. From the root of the repository:

```bash
node --test "site/lib/*.test.mjs"      # the tests of the build
node site/build.mjs                     # build into site/dist
node site/build.mjs --check             # build, then verify the result; exits with 1 on a problem
python3 -m http.server -d site/dist 8000  # look at it at http://localhost:8000
```

The sitemap takes the date of each page from the git history, and the count of releases comes from the tags, so build with the
full history (a shallow clone gives wrong dates and a count of zero).

`--check` is what stops a bad site from going out. It fails when:

- a language lacks a sentence another has, or has one more, or a translation drops a `{slot}`, a `` `code` `` span or an
  *emphasis* that the English sentence has;
- a link or a `#anchor` of the site does not resolve, or a link to a `.md` file is left;
- an image has no size or no alt text, a page has two `h1`, or an id is repeated;
- a title is not between 30 and 62 wide, or a description is not between 110 and 165 (a Chinese character counts twice), or two
  pages share one;
- a page lacks its canonical or its `hreflang` links, its structured data is not valid JSON, or the sitemap does not list every
  page once with a date;
- the card of a page (`og:image`) is not a 1200 by 630 PNG of the site, or the manifest names an icon that is missing;
- a guide of `docs/` is not in `site/docs.json`, or a guide named there does not exist;
- the colours of the page do not keep a contrast of 4.5 to 1 where they carry text.

## How it is organised

| Path | What it holds |
|---|---|
| `site/site.json` | The address, the repository and the languages (path, `lang`, `hreflang`, Open Graph locale) |
| `site/template.html`, `site/docs.html`, `site/404.html`, `site/partials/` | The page of the landing, of a guide, of an address that is not found, and what they share |
| `site/i18n/<code>.json` | Every sentence of the landing and of the chrome of the documentation, one file per language |
| `site/docs.json` | The sections of the sidebar and the guides in each, in order |
| `site/assets/` | The stylesheet, the two scripts, the fonts (all under the SIL Open Font Licence, with their licences) and the screenshots in `webp` |
| `site/static/` | Copied as they are: `CNAME`, `robots.txt`, the icons and the social cards |
| `site/lib/` | The build: a template engine, a Markdown renderer, the code highlighter, the checks, and their tests |
| `site/brand.mjs` | Draws the social cards and the icons with Chrome |

Some rules the build follows:

- **Relative links.** Every link between pages is relative, so the site works at `ranzip.com`, at `luispeixoto.github.io/ranzip/`
  and on a local server. Only the canonical addresses, the `hreflang` links, the sitemap and the cards use `https://ranzip.com`.
  The page that is not found is the one exception: it can be asked for at any depth, so it links from the root.
- **The colours come from the logo.** `site/lib/palette.mjs` reads the gradient of `design/assets/Logos/ranzip-logo.svg` and derives
  every other colour from it; change the logo and the site follows. It measures the contrast of each pair of text and background
  and reports the ones that fail as problems of the build.
- **Text is never read as a template.** The template engine parses a page once; a value, such as a guide that shows
  `{{path}}` in its examples, is put in as text.
- **Scripts only add.** Without JavaScript the pages read the same. `main.js` adds the highlight of the steps, the tabs of the
  installers, the language menu and the demonstration; `docs.js` adds search, the reading theme, the copy buttons and the
  highlight of the table of contents.
- **Links out of `docs/`.** A link from a guide to another guide becomes a link to its page. A link to a decision record, an
  audit, a crate or a file outside `docs/` becomes a link to that file on GitHub.

## Adding or changing a language

1. Add the language to `site/site.json`.
2. Copy `site/i18n/en.json` and translate the sentences. Keep the `{slots}`, the `` `code` `` and the `*emphasis*`; write prose
   that sounds natural, not a word-for-word copy. The check tells you what is missing.
3. Build with `--check`, read the pages, and draw the cards (below).

## The social cards and the icons

A link to the site shows a card with the headline of the language of the page. They are drawn once and committed, so the build
needs no browser:

```bash
node site/brand.mjs     # needs Chrome; set RANZIP_CHROME to its path if it is not found
```

It writes `site/static/og/<language>.png` (1200 by 630) and the icons: the favicon, the one of Apple devices and the two of the
manifest. Draw them again when the headline of a language, the logo or the fonts change.

## The art of the README

The four READMEs open with pictures drawn in the identity of the site: a hero, the journey from a sentence to a delivered branch,
the approval card and a closing band, one set per language, plus six small icons. They are SVG files in `docs/readme/`, committed,
so reading the README needs nothing:

```bash
node site/readme-art.mjs           # draw; needs Chrome (RANZIP_CHROME) and Python with fonttools and brotli (RANZIP_PYTHON)
node site/readme-art.mjs --check   # verify what is committed; needs neither
```

The colours come from the logo through the same palette as the site, and every sentence from `site/i18n/<language>.json`, so
the pictures and the site cannot say different things. Chrome breaks the sentences into lines with the real fonts; the fonts are
cut down to the characters used and embedded, because a picture in a README can load nothing. Three of them move when the
page opens (lines rise, a line is drawn, the log of an approval fills in) with the curve of the site, and each shows its finished
state at once when the reader asks for reduced motion. `--check` fails when a picture is missing, left over,
heavier than 140 kB, points outside itself, moves without honouring reduced motion, was drawn from other sentences or colours than
today's, or is not shown by its README. Redraw when the headline, the sentences of the journey or the demo, the logo or the fonts change.

## The screenshots

The screenshots on the landing page and in the guides are of the real app, not drawings. The ones on the landing page were
taken from a debug build of the app, started with `RANZIP_START_VIEW=<view>@dark` and a throwaway `RANZIP_HOME`, with a scripted
model (no network, no key) and a made-up help desk as the work. They are converted to `webp` in two widths, and only the
converted files are committed. The ones in the guides are those of `docs/screenshots`, converted the same way.

## Publishing

`.github/workflows/pages.yml` builds the site with the full history, runs the tests and `--check`, and deploys it with GitHub
Pages. It runs when a change to `site/`, `docs/`, `Cargo.toml`, the logo or the starter agents reaches `main`, when a release
is published (the version and the download names change), and by hand from the Actions tab. The CI workflow runs the same tests
and check on every pull request.

### The domain

`site/static/CNAME` names `ranzip.com`. The registrar must point the domain at GitHub Pages:

| Record | Name | Value |
|---|---|---|
| `A` | `@` | `185.199.108.153`, `185.199.109.153`, `185.199.110.153`, `185.199.111.153` |
| `AAAA` | `@` | `2606:50c0:8000::153`, `2606:50c0:8001::153`, `2606:50c0:8002::153`, `2606:50c0:8003::153` |
| `CNAME` | `www` | `luispeixoto.github.io` |

Any forwarding the registrar adds to the domain has to be removed. After the records spread (minutes to a day), turn on
"Enforce HTTPS" in the Pages settings of the repository. Verifying the domain in the account settings of GitHub (a `TXT` record)
keeps anyone else from publishing a site on it.

## Limits

- The guides are not translated (see above), so a reader in another language reaches English as soon as they open a guide.
- The builds that the site links to are not signed yet; the install section says so and links to
  [troubleshooting](troubleshooting.md#windows-smartscreen-or-macos-cannot-be-opened).
- The demonstration of an approval is made up for the page: it computes a real SHA-256 in the browser, but it runs no tool and
  keeps nothing.
- The Chinese text uses the fonts of the system, not a bundled font (a Chinese font is several megabytes).
- The count of releases and the dates of the sitemap need the git history; they are wrong in a shallow clone.
