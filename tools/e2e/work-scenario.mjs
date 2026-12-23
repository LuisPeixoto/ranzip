// The Work screen from the request to the delivery, with a fake model (tools/e2e/fake-model.mjs) and only the app (#175). What the
// person does is done in the window; git says what reached their repository.
import { execFileSync } from "node:child_process";
import { mkdirSync, writeFileSync } from "node:fs";
import { join } from "node:path";
import { providersToml, startFakeModel } from "./fake-model.mjs";
import { layoutProblems } from "./layout.mjs";
import { containingText, sleep, withText } from "./webdriver.mjs";
import { lanes, SCREENS, WORDS } from "./work-script.mjs";

const button = (text) => withText("button", text);
const enabled = (text) => `//button[normalize-space(.)=${JSON.stringify(text)} and not(@disabled)]`;
const inDialog = (text) => `//div[@role="dialog"]//button[normalize-space(.)=${JSON.stringify(text)} and not(@disabled)]`;
const nav = (label) => `//aside//nav//button[contains(normalize-space(.), ${JSON.stringify(label)})]`;
const field = (label, tag = "textarea") => `//label[starts-with(normalize-space(.), ${JSON.stringify(label)})]/following::${tag}[1]`;
// A round is a few model calls and a commit; a slow runner gets room.
const ROUNDS = { timeout: 180_000 };

/** The scenario; `ranzip` runs the command line on the data folder, before the app opens it. */
export function workScenario(ranzip) {
  let repository;
  let model;
  const git = (...args) => execFileSync("git", ["-C", repository, ...args], { encoding: "utf8" });
  const branches = () => git("for-each-ref", "--format=%(refname:short)", "refs/heads/ranzip").split("\n").filter(Boolean);
  const noTestData = () => {
    const history = git("log", "--all", "-p");
    if (history.includes(WORDS.secret)) throw new Error("The password of the test account is in the delivered history.");
    const files = git("log", "--all", "--name-only", "--format=").split("\n");
    if (files.includes("data/users.json")) throw new Error("data/users.json is in the delivered history.");
    if (!files.includes("src/server.js")) throw new Error(`The delivered branch does not hold what was built: ${files.join(", ")}`);
  };

  return {
    name: "a system goes from the request to the delivered branch in the Work screen",
    async setup(home) {
      repository = join(home, "project");
      mkdirSync(repository, { recursive: true });
      execFileSync("git", ["init", "--quiet", "--initial-branch=main", repository]);
      model = await startFakeModel(lanes(repository));
      writeFileSync(join(home, "providers.toml"), providersToml(model.port));
      for (const template of ["software-engineer", "code-reviewer"]) ranzip(home, "agent", "add", "--template", template);
    },
    async teardown() {
      model?.close();
    },
    async run(s) {
      const tell = async (text) => {
        const box = await s.waitFor(`//textarea[@id=//label[normalize-space(.)="Message to the assistant"]/@for]`, { label: "the assistant's box" });
        await s.type(box, text);
        await s.clickOn(`//button[@aria-label="Send" and not(@disabled)]`, { label: "Send" });
      };
      // The language is kept by the web view, not by the data folder: the scenario before this one leaves another.
      await s.execute(`localStorage.setItem("ranzip.locale", "en"); location.reload();`);
      await sleep(1500);
      await s.clickOn(nav("Assistant"));
      await tell(WORDS.request);
      await s.waitFor(containingText("*", WORDS.question), { label: "the interview's question", ...ROUNDS });
      await tell(WORDS.reply);
      await s.clickOn(enabled("Approve plan"), ROUNDS);

      const openWork = async (activity = nav("Activity"), tab = `//*[@role="tab"][starts-with(normalize-space(.), "Work")]`, filter) => {
        await s.clickOn(activity, { label: "Activity" });
        await s.clickOn(tab, { label: "the Work tab" });
        if (filter) await s.clickOn(filter, { label: "the list of all work" });
        await s.clickOn(`(//main//*[normalize-space(text())=${JSON.stringify(WORDS.title)}])[1]`, { label: "the work in the list" });
      };
      await openWork();

      // Requirements and screens, and a change before Start: the review that follows is another one.
      await s.waitFor(enabled("Start the build"), { label: "the review of the design", ...ROUNDS });
      const fingerprint = async () => {
        const [line] = await s.find(`//button[normalize-space(.)="Start the build"]/following::p[contains(@class, "mono")][1]`);
        return line ? await s.text(line).catch(() => "") : "";
      };
      const before = await fingerprint();
      await s.type(await s.waitFor(field("Ask for a change")), WORDS.change);
      await s.clickOn(enabled("Ask for this change"));
      let after = before;
      for (let i = 0; i < 720 && (after === "" || after === before); i++) {
        await sleep(250);
        after = await fingerprint();
      }
      if (after === "" || after === before) throw new Error("The change never made a new review.");
      await s.clickOn(enabled("Start the build"), ROUNDS);

      // The question of the first round of the build.
      await s.clickOn(enabled("Answer"), ROUNDS);
      await s.clickOn(`//div[@role="dialog"]//label[normalize-space(.)=${JSON.stringify(WORDS.answer)}]`, { label: "the option" });
      await s.clickOn(inDialog("Answer"));

      // The second round spends the envelope. Before widening it: the reported problem, and the screens no browser can prove here.
      await s.waitFor(enabled("Widen envelope"), { label: "the spent envelope", ...ROUNDS });
      await s.clickOn(enabled("Leave as it is"));
      await s.type(await s.waitFor(`//div[@role="dialog"]//textarea`), WORDS.reason);
      await s.clickOn(inDialog("Leave it"));
      await s.waitFor(containingText("*", WORDS.reason), { label: "the reason beside the problem" });
      for (const screen of SCREENS) {
        const accept = `Accept ${screen} by name`;
        await s.clickOn(`//button[@aria-label=${JSON.stringify(accept)} and not(@disabled)]`, { label: accept });
        await s.clickOn(`//div[@role="group" and @aria-label=${JSON.stringify(accept)}]//button[normalize-space(.)="Yes, accept" and not(@disabled)]`, { label: `confirming ${screen}` });
      }
      await s.clickOn(enabled("Widen envelope"));
      const rounds = await s.waitFor(`//div[@role="dialog"]${field("Rounds", "input")}`, { label: "the rounds field" });
      await s.clickOn(`//div[@role="dialog"]${field("Rounds", "input")}`);
      await s.clear(rounds);
      await s.type(rounds, "4");
      await s.clickOn(inDialog("Widen envelope"));

      // Delivered, taken back and delivered again.
      const deliver = async () => {
        await s.clickOn(enabled("Deliver"), ROUNDS);
        await s.clickOn(inDialog("Deliver"));
        await s.clickOn(inDialog("Close"), { label: "closing what came of it" });
        if (branches().length !== 1) throw new Error(`The delivery left these branches: ${branches().join(", ") || "none"}`);
      };
      await deliver();
      noTestData();
      await s.clickOn(enabled("Undo delivery"));
      await s.clickOn(inDialog("Undo delivery"));
      for (let i = 0; i < 40 && branches().length; i++) await sleep(250);
      if (branches().length) throw new Error("Undoing left the branch in the repository.");
      await deliver();
      noTestData();
      if (model.unexpected.length) throw new Error(`The model was asked what the script does not say: ${JSON.stringify(model.unexpected.slice(0, 3))}`);

      // The Work screen at the smallest window, in every language.
      const found = [];
      for (const language of ["en", "pt-BR", "es", "zh-CN"]) {
        await s.execute(`localStorage.setItem("ranzip.locale", ${JSON.stringify(language)}); location.reload();`);
        await sleep(1500);
        await s.waitFor("//aside//nav//button", { label: `the sidebar in ${language}` });
        await s.resize(960, 600);
        // The words change with the language, so the way in is by place: Activity, its Work tab, and the list of all work.
        await openWork("(//aside//nav//button)[2]", `(//main//*[@role="tablist"])[1]//*[@role="tab"][2]`, `(//main//*[@role="tablist"])[2]//*[@role="tab"][2]`);
        await sleep(600);
        const problems = await s.execute(`return (${layoutProblems.toString()})();`);
        found.push(...problems.map((p) => `${language} 960×600: ${p}`));
      }
      if (found.length) throw new Error(`${found.length} layout problem(s):\n        ${found.slice(0, 20).join("\n        ")}`);
    },
  };
}
