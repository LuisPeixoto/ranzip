// The flows the end-to-end job drives through the built app (ADR-0042). Each scenario gets a session on a fresh data folder and writes in
// English, the language the app is in. They use what a person sees (a button's text, a page's title) and nothing the code could rename.
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { layoutProblems } from "./layout.mjs";
import { containingText, sleep, withText } from "./webdriver.mjs";
import { workScenario } from "./work-scenario.mjs";

// The command line and the test MCP server the job builds, for scenarios that need data already there.
const CLI = resolve(process.env.RANZIP_CLI ?? "target/debug/ranzip");
const FAKE_MCP = resolve(process.env.RANZIP_FAKE_MCP ?? "target/debug/ranzip-fake-mcp");
const ranzip = (home, ...args) => execFileSync(CLI, ["--home", home, ...args], { env: { ...process.env, RANZIP_SECRETS: "env" }, stdio: "inherit" });

// The sidebar only: the path in the top bar is a navigation too, with a button of its own.
const nav = (label) => `//aside//nav//button[contains(normalize-space(.), ${JSON.stringify(label)})]`;
// The sections of Settings, which have a navigation of their own.
const section = (label) => `//nav[@aria-label="Settings"]//button[contains(normalize-space(.), ${JSON.stringify(label)})]`;
const title = (text) => `//h1[normalize-space(.)=${JSON.stringify(text)}]`;
const button = (text) => withText("button", text);
// The sidebar's "New task" button also shows its shortcut, so its text is more than the label.
const tab = (label) => `//*[@role="tab"][contains(normalize-space(.), ${JSON.stringify(label)})]`;
const newRun = containingText("button", "New task");

export const scenarios = [
  {
    name: "the app starts on an empty data folder and every part of it opens",
    async run(s) {
      await s.waitFor(nav("Activity"), { label: "the sidebar" });
      const pages = [
        ["Home", null, `//label[normalize-space(.)="Your request"]`],
        ["Assistant", "Assistant"],
        ["Activity", null],
        ["Workflows", "Workflows"],
        ["Projects", "Projects"],
        ["Agents", "Agents"],
        ["Teams", "Teams"],
        ["Workforce", "Workforce"],
        ["AI models", "Choose your AI"],
        ["Integrations", "Integrations"],
        ["Memory", "Memory"],
        ["Documents", "Documents"],
        ["Settings", "Settings"],
      ];
      for (const [item, heading, mark] of pages) {
        await s.clickOn(nav(item), { label: `the ${item} entry in the sidebar` });
        // Activity opens on the list of work, which has tabs in place of a page title.
        await s.waitFor(mark ?? (heading ? title(heading) : tab("Runs")), { label: mark ? `the ${item} page` : heading ? `the page “${heading}”` : "the tabs of Activity" });
        const broken = await s.find(`//*[@role="alert"]`);
        if (broken.length) throw new Error(`The ${item} page shows an alert instead of its content: ${await s.text(broken[0])}`);
      }
    },
  },
  {
    name: "a run with the demo model finishes and is listed",
    async run(s) {
      await s.clickOn(newRun);
      await s.waitFor(title("New task"));
      await s.clickOn(button("What time is it?"));
      await s.clickOn(button("Start task"));
      await s.waitFor(containingText("*", "Completed"), { timeout: 60_000, label: "the run to complete" });
      await s.clickOn(nav("Activity"));
      await s.clickOn(tab("Runs"));
      await s.waitFor(containingText("*", "What time is it?"), { label: "the run in the list" });
    },
  },
  {
    name: "a task written on Home starts and finishes",
    async run(s) {
      await s.clickOn(nav("Home"));
      await s.waitFor("//form//textarea", { label: "the box on Home" });
      const [box] = await s.find("//form//textarea");
      await s.type(box, "What time is it?");
      await s.clickOn(button("Start"));
      await s.waitFor(containingText("*", "Completed"), { timeout: 60_000, label: "the run to complete" });
    },
  },
  {
    name: "a change waits for a person, and an answer lets the run go on",
    async run(s) {
      for (const answer of ["Approve", "Refuse"]) {
        await s.clickOn(newRun);
        await s.clickOn(button("What is 17*23 and save it as result"));
        await s.clickOn(button("Start task"));
        // `notes.put` asks first: the run stops at an approval card until a person answers.
        await s.waitFor(button(answer), { timeout: 60_000, label: `the ${answer} button of the approval` });
        await s.clickOn(button(answer));
        await s.waitFor(containingText("*", "Completed"), { timeout: 60_000, label: `the run to complete after “${answer}”` });
      }
    },
  },
  {
    name: "a project takes a task and the board shows it",
    async run(s) {
      await s.clickOn(nav("Projects"));
      await s.clickOn(button("New project"));
      const [name] = await s.find(`//label[contains(normalize-space(.), "Name")]/following::input[1] | //input[@placeholder="Q4 Operations"]`);
      if (!name) throw new Error("The new-project form has no name field.");
      await s.type(name, "Release plan");
      const [key] = await s.find(`//input[@maxlength="5"]`);
      if (key) await s.type(key, "REL");
      await s.clickOn(button("Create project"));
      await s.waitFor(containingText("*", "Release plan"), { label: "the project" });
    },
  },
  {
    name: "Settings says how long conversations, runs and traces are handled, and Documents offers reading scans",
    async run(s) {
      await s.clickOn(nav("Settings"));
      await s.waitFor(title("Settings"));
      for (const [name, card] of [["History", "Keep runs"], ["Advanced", "Telemetry"], ["General", "Summarise long conversations"]]) {
        await s.clickOn(section(name), { label: `the ${name} section` });
        await s.waitFor(containingText("*", card), { label: `the “${card}” setting` });
      }
      // Reaching a switch with the keyboard moves the page's own scroll area, never the window: the app once left the screen.
      const moved = await s.execute(`
        const switches = [...document.querySelectorAll('input[type="checkbox"]:not(:disabled)')];
        switches.at(-1).focus();
        return { switches: switches.length, window: document.documentElement.scrollTop };
      `);
      if (!moved.switches) throw new Error("Settings has no switch to reach.");
      if (moved.window !== 0) throw new Error(`Focusing a switch scrolled the whole window by ${moved.window} px.`);
      await s.clickOn(nav("Documents"));
      await s.waitFor(title("Documents"));
      await s.waitFor(containingText("*", "Reading scans"), { label: "the reading scans card" });
    },
  },
  {
    name: "New task offers limits, a way to attach files, and an estimate that says it is rough on a new data folder",
    async run(s) {
      await s.clickOn(newRun);
      await s.waitFor(title("New task"));
      await s.waitFor(containingText("*", "Limits"), { label: "the limits card" });
      await s.waitFor(button("Attach"), { label: "the Attach button" });
      await s.clickOn(button("What time is it?"));
      await s.waitFor(containingText("*", "A rough guess"), { timeout: 30_000, label: "the estimate saying it is a rough guess" });
    },
  },
  {
    name: "the workforce of an empty organisation invites you to hire the first worker",
    async run(s) {
      await s.clickOn(nav("Workforce"));
      await s.waitFor(title("Workforce"));
      await s.waitFor(containingText("*", "No workers yet"), { label: "the empty state" });
      await s.waitFor(button("Hire a worker"), { label: "the hire button" });
    },
  },
  {
    name: "a new local MCP server shows how it is sandboxed",
    setup(home) {
      ranzip(home, "mcp", "add", "probe", "--command", "some-server");
    },
    async run(s) {
      await s.clickOn(nav("Integrations"));
      await s.clickOn(containingText("button", "probe"), { label: "the server's card" });
      await s.clickOn(button("Details"), { label: "the Details tab" });
      await s.waitFor(`//section[@aria-label="Sandbox"]`, { label: "the sandbox section" });
    },
  },
  {
    name: "what a server asks while its tool runs is answered in the run",
    setup(home) {
      ranzip(home, "mcp", "add", "fake", "--command", FAKE_MCP, "--arg=--era", "--arg=legacy", "--arg=--ask");
      // The test server is the built binary, which a sandbox would not let run from here.
      ranzip(home, "mcp", "sandbox", "fake", "--mode", "off");
      ranzip(home, "mcp", "enable", "fake", "--yes");
      ranzip(home, "mcp", "tools", "fake");
      ranzip(home, "mcp", "review", "fake", "--approve", "echo");
    },
    async run(s) {
      await s.clickOn(newRun);
      await s.waitFor(title("New task"));
      const [prompt] = await s.find(`//textarea[@id="prompt"]`);
      if (!prompt) throw new Error("New task has no prompt.");
      await s.type(prompt, "Try it [tool:mcp.fake.echo]");
      await s.clickOn(`//button[@aria-pressed and contains(normalize-space(.), "fake")]`, { label: "the fake server" });
      await s.clickOn(button("Start task"));
      await s.clickOn(button("Approve"), { timeout: 60_000, label: "the tool's approval" });
      // The server asks for the model and a question at once; they are answered in whatever order they appear. A card's buttons are
      // disabled while another answer is being sent, and a click on a disabled button does nothing without an error, so only
      // enabled buttons are clicked, and the requests count as answered when both cards are gone.
      const enabled = (text) => `//button[normalize-space(.)=${JSON.stringify(text)} and not(@disabled)]`;
      // A card can be redrawn between finding a button and clicking it; the next round finds it again.
      const press = (element) => s.click(element).then(() => true, () => false);
      const answered = new Set();
      let open = true;
      for (let i = 0; i < 240 && open; i++) {
        const [allow] = await s.find(enabled("Allow once"));
        if (allow && (await press(allow))) answered.add("model");
        const [send] = await s.find(enabled("Send answer"));
        if (send) {
          const [repo] = await s.find(`//label[normalize-space(.)="repo*" or normalize-space(.)="repo"]/following::input[1]`);
          if (repo) {
            await s.type(repo, "ranzip").catch(() => {});
            if (await press(send)) answered.add("question");
          }
        }
        await new Promise((r) => setTimeout(r, 250));
        const cards = (await s.find(button("Allow once"))).length + (await s.find(button("Send answer"))).length;
        open = answered.size < 2 || cards > 0;
      }
      if (answered.size < 2) throw new Error(`Only these requests appeared: ${[...answered].join(", ") || "none"}`);
      if (open) throw new Error("A request was answered but its card stayed: the answer was not taken.");
      await s.waitFor(containingText("*", "Completed"), { timeout: 60_000, label: "the run to complete" });
    },
  },
  {
    name: "a finished run is replayed on another model and compared with the original",
    async run(s) {
      await s.clickOn(newRun);
      await s.waitFor(title("New task"));
      await s.clickOn(button("What time is it?"));
      await s.clickOn(button("Start task"));
      await s.waitFor(containingText("*", "Completed"), { timeout: 60_000, label: "the run to complete" });
      await s.clickOn(button("Replay on another model"));
      await s.clickOn(`//div[@role="dialog"]//button[normalize-space(.)="Replay"]`, { label: "the dialog's Replay" });
      await s.waitFor(containingText("*", "Compared with the original"), { timeout: 60_000, label: "the comparison card" });
      await s.waitFor(containingText("*", "nothing was executed"), { label: "that the recording answered the tools" });
    },
  },
  {
    name: "a team shows its versions and an agent's evaluations offer batch judging",
    setup(home) {
      ranzip(home, "team", "add", "--template", "research-desk");
    },
    async run(s) {
      await s.clickOn(nav("Teams"));
      await s.clickOn(containingText("button", "research-desk"), { label: "the research desk" });
      await s.waitFor(containingText("h2", "Versions"), { label: "the team's versions" });
      await s.waitFor(containingText("*", "From the research-desk template."), { label: "why the version was made" });
      await s.clickOn(nav("Agents"));
      await s.clickOn(containingText("button", "writer"), { label: "the writer" });
      await s.clickOn(`//button[@role="tab" and contains(normalize-space(.), "Eval")]`, { label: "the evaluations tab" });
      await s.waitFor(containingText("*", "Judge in a batch"), { label: "the batch switch" });
    },
  },
  {
    name: "the workflow editor offers the New ticket trigger and the Pull request step",
    async run(s) {
      await s.clickOn(nav("Workflows"));
      await s.clickOn(button("New workflow"));
      const [name] = await s.find(`//input[@maxlength="80"]`);
      if (!name) throw new Error("The new-workflow form has no name field.");
      await s.type(name, "Triage");
      await s.clickOn(button("Create"));
      for (const step of ["New ticket", "Pull request"]) {
        await s.waitFor(`//aside//button[contains(normalize-space(.), ${JSON.stringify(step)})]`, { label: `“${step}” in the palette` });
      }
    },
  },
  {
    name: "a board with its own lanes shows them and offers to edit them, and a project file can be imported",
    setup(home) {
      ranzip(home, "project", "create", "REL", "Release");
      ranzip(home, "project", "lanes", "REL", "--set", "Ideas:backlog", "--set", "Building:in-progress", "--set", "QA:review", "--set", "Shipped:done");
    },
    async run(s) {
      await s.clickOn(nav("Projects"));
      await s.waitFor(button("Import"), { label: "the Import button" });
      await s.clickOn(containingText("button", "Release"), { label: "the project's card" });
      for (const lane of ["Ideas", "Building", "QA", "Shipped"]) {
        await s.waitFor(`//section[starts-with(@aria-label, ${JSON.stringify(`${lane},`)})]`, { label: `the lane “${lane}”` });
      }
      await s.clickOn(button("Edit lanes"));
      await s.waitFor(`//div[@role="dialog"]//button[contains(normalize-space(.), "Add a lane")]`, { label: "the lanes dialog" });
    },
  },
  {
    name: "a worker is moved to another department from the keyboard, and an org chart can be imported",
    setup(home) {
      ranzip(home, "agent", "add", "--template", "researcher");
      ranzip(home, "worker", "hire", "researcher", "--role", "Analyst", "--dept", "operations");
    },
    async run(s) {
      await s.clickOn(nav("Workforce"));
      await s.waitFor(button("Import"), { label: "the Import button" });
      await s.clickOn(containingText("button", "Departments"), { label: "the Departments view" });
      const card = await s.waitFor(`//section[starts-with(@aria-label, "Operations,")]//li//button`, { label: "the worker's card" });
      // M picks the card up, the right arrow chooses the next department, Enter drops it.
      for (const key of ["m", "\uE014", "\uE007"]) await s.type(card, key);
      await s.waitFor(`//section[starts-with(@aria-label, "Research,")]//li//button`, { label: "the card in Research" });
      await s.clickOn(button("Import"));
      await s.waitFor(containingText("h2", "Import an org chart"), { label: "the import dialog" });
    },
  },
  {
    name: "a run is deleted from the list and from its own page, and the list says there is none",
    async run(s) {
      const confirm = (text) => `//div[@role="dialog"]//button[normalize-space(.)=${JSON.stringify(text)}]`;
      for (let i = 0; i < 2; i++) {
        await s.clickOn(newRun);
        await s.clickOn(button("What time is it?"));
        await s.clickOn(button("Start task"));
        await s.waitFor(containingText("*", "Completed"), { timeout: 60_000, label: "the run to complete" });
      }
      // The second run is still open: it is deleted from its page, which goes back to the list.
      await s.clickOn(button("Delete"), { label: "the run's Delete button" });
      await s.waitFor(containingText("h2", "Delete this run?"), { label: "the question" });
      await s.waitFor(containingText("*", "what it cost"), { label: "what is kept" });
      await s.clickOn(confirm("Delete 1 run"));
      await s.waitFor(title("Runs"), { label: "the list of runs" });
      await s.clickOn(`//button[starts-with(@aria-label, "Delete the run:")]`, { label: "the other run's delete button" });
      await s.clickOn(confirm("Delete 1 run"));
      await s.waitFor(containingText("*", "No runs yet"), { timeout: 30_000, label: "the empty list" });
    },
  },
  {
    name: "a conversation with an agent is renamed and deleted from the chat",
    setup(home) {
      ranzip(home, "agent", "add", "--template", "writer");
      ranzip(home, "run", "Draft a note", "--agent", "writer", "--model", "demo", "--conversation", "notes");
    },
    async run(s) {
      await s.clickOn(nav("Agents"));
      await s.clickOn(containingText("button", "writer"), { label: "the writer" });
      const thread = (text) => `//aside//button[contains(normalize-space(.), ${JSON.stringify(text)})]`;
      await s.clickOn(thread("Draft a note"), { label: "the conversation" });
      await s.clickOn(`//button[starts-with(@aria-label, "Rename the conversation:")]`, { label: "rename" });
      const name = await s.waitFor(`//div[@role="dialog"]//input`, { label: "the name field" });
      await s.type(name, " for today");
      await s.clickOn(button("Save name"));
      await s.waitFor(thread("Draft a note for today"), { label: "the new name" });
      await s.clickOn(`//button[starts-with(@aria-label, "Delete the conversation:")]`, { label: "delete" });
      await s.clickOn(`//div[@role="dialog"]//button[normalize-space(.)="Delete conversation"]`, { label: "the confirmation" });
      await s.waitFor(containingText("*", "No conversations yet"), { timeout: 30_000, label: "the empty list" });
    },
  },
  {
    name: "an archived agent is deleted from the gallery with its conversations",
    setup(home) {
      ranzip(home, "agent", "add", "--template", "writer");
      ranzip(home, "run", "Draft a note", "--agent", "writer", "--model", "demo", "--conversation", "notes");
    },
    async run(s) {
      await s.clickOn(nav("Agents"));
      await s.clickOn(containingText("button", "writer"), { label: "the writer" });
      await s.clickOn(`//button[@aria-label="Archive this agent"]`, { label: "archive" });
      await s.clickOn(containingText("button", "Archived 1"), { label: "the Archived filter" });
      await s.clickOn(button("Delete"), { label: "the card's Delete button" });
      await s.clickOn(`//div[@role="dialog"]//label[normalize-space(.)="Also delete its conversations"]`, { label: "the choice" });
      await s.clickOn(`//div[@role="dialog"]//button[normalize-space(.)="Delete agent"]`, { label: "the confirmation" });
      await s.waitFor(containingText("*", "No agents yet"), { timeout: 30_000, label: "the empty gallery" });
    },
  },
  {
    name: "two memories are ticked and forgotten together",
    setup(home) {
      ranzip(home, "memory", "add", "Reviews go to Ana.");
      ranzip(home, "memory", "add", "Releases are on Tuesdays.");
    },
    async run(s) {
      await s.clickOn(nav("Memory"));
      await s.clickOn(containingText("button", "Facts and preferences"), { label: "the facts" });
      const tick = (text) => `//label[.//input[@aria-label=${JSON.stringify(`Select: ${text}`)}]]`;
      await s.clickOn(tick("Reviews go to Ana."), { label: "the first memory" });
      await s.clickOn(tick("Releases are on Tuesdays."), { label: "the second memory" });
      await s.clickOn(button("Forget 2"));
      await s.clickOn(`//div[@role="dialog"]//button[normalize-space(.)="Forget 2"]`, { label: "the confirmation" });
      await s.waitFor(containingText("*", "Nothing is remembered yet"), { timeout: 30_000, label: "the empty memory" });
    },
  },
  {
    name: "what is typed in the hire form stays while the screen behind it refreshes",
    async run(s) {
      await s.clickOn(nav("Workforce"));
      await s.clickOn(button("Hire a worker"), { label: "the Hire a worker button" });
      const role = await s.waitFor(`//div[@role="dialog"]//label[starts-with(normalize-space(.), "Role")]/following::input[1]`, { label: "the Role field" });
      await s.type(role, "Release analyst");
      // The screen reads the organisation again every 4 seconds; the form used to be filled again with each read.
      await sleep(10_000);
      const kept = await s.execute(`return [...document.querySelectorAll('[role="dialog"] input')].map((input) => input.value)`);
      if (!kept.includes("Release analyst")) throw new Error(`The role that was typed is gone; the fields hold ${JSON.stringify(kept)}.`);
    },
  },
  {
    name: "a provider turned off is off at once, with nothing to restart",
    async run(s) {
      await s.clickOn(nav("AI models"));
      await s.clickOn(`//ul[@aria-label="AI models"]//button[contains(normalize-space(.), "Ollama")]`, { label: "Ollama in the list" });
      const toggle = `//label[.//input[@aria-label="ollama is on"]]`;
      await s.waitFor(`${toggle}[normalize-space(.)="On"]`, { label: "Ollama on" });
      await s.clickOn(toggle, { label: "the switch" });
      await s.waitFor(`${toggle}[normalize-space(.)="Off"]`, { label: "Ollama off" });
      await s.clickOn(toggle, { label: "the switch again" });
      await s.waitFor(`${toggle}[normalize-space(.)="On"]`, { label: "Ollama on again" });
    },
  },
  {
    name: "a built-in provider is removed and brought back from Other provider",
    async run(s) {
      const inList = `//ul[@aria-label="AI models"]//button[contains(normalize-space(.), "Gemini")]`;
      await s.clickOn(nav("AI models"));
      await s.clickOn(inList, { label: "Gemini in the list" });
      await s.clickOn(button("Remove provider"));
      await s.clickOn(`//div[@role="dialog"]//button[normalize-space(.)="Remove provider"]`, { label: "the confirmation" });
      await s.waitFor(containingText("*", "Gemini was removed"), { label: "the notice" });
      if ((await s.find(inList)).length) throw new Error("Gemini is still listed after it was removed.");
      await s.clickOn(button("Other provider"));
      await s.clickOn(`//div[@role="dialog"]//button[normalize-space(.)="Bring back"]`, { label: "bringing it back" });
      await s.waitFor(inList, { label: "Gemini listed again" });
    },
  },
  {
    name: "the workflow editor offers the steps for other workflows and tasks",
    setup(home) {
      ranzip(home, "project", "create", "OPS", "Operations");
    },
    async run(s) {
      await s.clickOn(nav("Workflows"));
      await s.clickOn(button("New workflow"));
      const [name] = await s.find(`//input[@maxlength="80"]`);
      if (!name) throw new Error("The new-workflow form has no name field.");
      await s.type(name, "Report");
      await s.clickOn(button("Create"));
      for (const step of ["Run a workflow", "Task changes", "Make a task"]) {
        await s.waitFor(`//aside//button[contains(normalize-space(.), ${JSON.stringify(step)})]`, { label: `“${step}” in the palette` });
      }
      await s.waitFor(containingText("*", "Budget per period"), { label: "the period budget" });
    },
  },
  {
    name: "an agent is made from scratch and then duplicated",
    async run(s) {
      const field = (label) => `//label[starts-with(normalize-space(.), ${JSON.stringify(label)})]/following::input[1]`;
      await s.clickOn(nav("Agents"));
      await s.clickOn(button("New agent"));
      await s.clickOn(`//div[@role="dialog"]//button[contains(normalize-space(.), "From scratch")]`, { label: "from scratch" });
      const name = await s.waitFor(field("Name"), { label: "the name field" });
      await s.type(name, "Contract reviewer");
      await s.clickOn(button("Create agent"));
      await s.waitFor(title("Contract reviewer"), { label: "the new agent's page" });
      await s.waitFor(containingText("*", "contract-reviewer"), { label: "the suggested short name" });
      await s.clickOn(`//button[@aria-label="Duplicate this agent"]`, { label: "duplicate" });
      await s.clickOn(`//div[@role="dialog"]//button[normalize-space(.)="Duplicate"]`, { label: "the confirmation" });
      await s.waitFor(title("Contract reviewer (copy)"), { label: "the copy's page" });
    },
  },
  {
    name: "every screen fits at the smallest, usual and wide windows, in every language",
    setup(home) {
      ranzip(home, "agent", "add", "--template", "writer");
      ranzip(home, "run", "Draft a note", "--agent", "writer", "--model", "demo", "--conversation", "notes");
      try {
        // It stops for an approval, which the command line reports as not finished.
        ranzip(home, "run", "What is 17*23 and save it as result", "--model", "demo", "--allow-all-tools");
      } catch {}
      ranzip(home, "project", "create", "OPS", "Operations");
      ranzip(home, "task", "add", "OPS", "Triage the incident backlog", "--priority", "high", "--due", "2027-01-15", "--start", "2027-01-04");
      ranzip(home, "memory", "add", "Reviews go to Ana.", "--subject", "reviews");
      ranzip(home, "worker", "hire", "writer", "--role", "Technical writer", "--dept", "operations");
      ranzip(home, "workflow", "import", resolve("crates/ranzip-workflows/starters/incident-triage.workflow.json"));
      ranzip(home, "mcp", "add", "probe", "--command", "some-server");
      // A conversation with the assistant, answered by the demo model, so that its screen has a thread to lay out.
      try {
        ranzip(home, "assistant", "What is waiting for me?", "--model", "demo");
      } catch {}
    },
    async run(s) {
      const found = [];
      // What opens each screen: an entry of the sidebar by its place (the words change with the language), then something in it
      // that is the person's own, which does not.
      const screens = [
        // The button above the sidebar opens New task.
        { xpath: "(//aside//button)[1]", name: "New task" },
        // The entries of a built app: Home to Documents, then Settings (the design system is a developer build's).
        ...Array.from({ length: 13 }, (_, i) => ({ nav: i + 1 })),
        // The three tabs of Activity: the inbox, work and every run.
        { nav: 2, tab: 1 },
        { nav: 2, tab: 2 },
        { nav: 2, tab: 3 },
        { nav: 3, open: "What is waiting for me?" },
        { nav: 2, tab: 3, open: "Draft a note" },
        { nav: 2, tab: 3, open: "What is 17*23 and save it as result" },
        { nav: 4, open: "Incident triage" },
        { nav: 5, open: "Operations" },
        { nav: 6, open: "writer" },
      ];
      for (const language of ["en", "en-XA", "pt-BR", "es", "zh-CN"]) {
        await s.execute(`localStorage.setItem("ranzip.locale", ${JSON.stringify(language)}); location.reload();`);
        await sleep(1500);
        await s.waitFor("//aside//nav//button", { label: `the sidebar in ${language}` });
        // Wide windows are where space is wasted, which does not depend on the language: they are tried in the first one.
        const wide = language === "en" ? [[1920, 1080], [2560, 1440]] : [];
        for (const [width, height] of [[960, 600], [1280, 820], [1440, 900], ...wide]) {
          await s.resize(width, height);
          for (const screen of screens) {
            await s.clickOn(screen.xpath ?? `(//aside//nav//button)[${screen.nav}]`, { label: screen.name ?? `sidebar entry ${screen.nav}` });
            if (screen.tab) await s.clickOn(`(//main//*[@role="tablist"]//*[@role="tab"])[${screen.tab}]`, { label: `tab ${screen.tab} of Activity` });
            if (screen.open) await s.clickOn(`(//main//*[normalize-space(text())=${JSON.stringify(screen.open)}])[1]`, { label: `“${screen.open}”` });
            await sleep(600);
            const problems = await s.execute(`return (${layoutProblems.toString()})();`);
            const where = `${language} ${width}×${height} ${screen.name ?? `entry ${screen.nav}`}${screen.tab ? ` tab ${screen.tab}` : ""}${screen.open ? ` ${screen.open}` : ""}`;
            found.push(...problems.map((p) => `${where}: ${p}`));
          }
        }
      }
      if (found.length) throw new Error(`${found.length} layout problem(s):\n        ${found.slice(0, 40).join("\n        ")}`);
    },
  },
  workScenario(ranzip),
];
