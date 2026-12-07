// Renders every screen of the design system (design/components/Screen*/preview.html) into design/screens/*.png with a
// headless browser. Run from the repository root after `npm ci` in apps/desktop (the fonts come from there):
//   node tools/render-screens.mjs            every screen
//   node tools/render-screens.mjs Settings   the screens whose folder name has this text
// CHROME names the browser when it is not where it usually is.
import { execFileSync } from "node:child_process";
import { existsSync, mkdtempSync, readFileSync, readdirSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath, pathToFileURL } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const design = join(root, "design");
const fonts = join(root, "apps/desktop/node_modules/@fontsource-variable");
const chrome = process.env.CHROME ?? [
  "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
  "C:/Program Files/Google/Chrome/Application/chrome.exe",
  "/usr/bin/google-chrome",
  "/usr/bin/chromium",
].find(existsSync);
if (!chrome) throw new Error("No browser found: set CHROME to a Chrome or Chromium program.");

// Images whose name is not the folder's, and the screens that are also drawn wide to show how they use the window.
const names = { AgentVersions: "agent-versions-and-evals", Logs: "logs-and-traces", Providers: "providers-and-keys", Settings: "settings-permissions" };
const wide = ["SettingsGeneral", "Workforce"];

// Without them the browser would quietly draw with other letters, and the images would still be written.
for (const file of ["inter/files/inter-latin-wght-normal.woff2", "jetbrains-mono/files/jetbrains-mono-latin-wght-normal.woff2"]) {
  if (!existsSync(join(fonts, file))) throw new Error(`The font ${file} is missing: run npm ci in apps/desktop.`);
}

const face = (family, file) =>
  `@font-face { font-family: "${family}"; src: url("${pathToFileURL(join(fonts, file))}") format("woff2"); font-weight: 100 900; }`;
const head = (width) => `<link rel="stylesheet" href="${pathToFileURL(join(design, "tokens.css"))}">
<link rel="stylesheet" href="${pathToFileURL(join(design, "components/bundle.css"))}">
<style>${face("Inter Variable", "inter/files/inter-latin-wght-normal.woff2")}
${face("JetBrains Mono Variable", "jetbrains-mono/files/jetbrains-mono-latin-wght-normal.woff2")}
.rz-app { width: ${width}px; }</style>
<script src="${pathToFileURL(join(design, "components/bundle.js"))}"></script>`;

const only = process.argv[2];
const work = mkdtempSync(join(tmpdir(), "ranzip-screens-"));
let rendered = 0;
try {
  for (const folder of readdirSync(join(design, "components")).filter((n) => n.startsWith("Screen") && (!only || n.includes(only)))) {
    const screen = folder.slice("Screen".length);
    const source = readFileSync(join(design, "components", folder, "preview.html"), "utf8");
    const height = Number(/@dsCard[^>]*height=(\d+)/.exec(source)?.[1] ?? 900);
    const name = names[screen] ?? screen.replace(/(?<=[a-z0-9])(?=[A-Z])/g, "-").toLowerCase();
    for (const [width, suffix] of wide.includes(screen) ? [[1440, ""], [1920, "-1920"]] : [[1440, ""]]) {
      const page = join(work, `${name}${suffix}.html`);
      writeFileSync(page, source.replace("<head>", `<head>${head(width)}`));
      execFileSync(chrome, [
        "--headless=new", "--disable-gpu", "--hide-scrollbars", "--force-device-scale-factor=1", "--allow-file-access-from-files",
        `--user-data-dir=${join(work, "profile")}`, `--window-size=${width},${height}`, "--virtual-time-budget=2000",
        `--screenshot=${join(design, "screens", `${name}${suffix}.png`)}`, pathToFileURL(page).href,
      ], { stdio: "ignore", timeout: 60_000 });
      rendered += 1;
    }
  }
} finally {
  rmSync(work, { recursive: true, force: true });
}
console.log(`${rendered} screen image(s) rendered into design/screens`);
