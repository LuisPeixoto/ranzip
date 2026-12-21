# Tools

A tool is something the model can ask the runtime to do. Built-in and external tools look the same to the runtime. The
contract is shaped like the Model Context Protocol's tool definition ([ADR-0008](adr/0008-tool-contract.md)), so an MCP
adapter in Phase 4 is just another implementation.

## The contract

```rust
pub struct ToolSpec {
    id: String,                 // "math.evaluate": stable, and the name the model uses
    name: String,               // "Calculator": for people
    description: String,        // written for the model
    input_schema: Value,        // JSON Schema of the arguments
    output_schema: Option<Value>,
    annotations: ToolAnnotations,   // read_only, destructive, idempotent, open_world
    required_permissions: Vec<Permission>,
    requires_approval: bool,
    timeout_ms: u64,
    max_output_bytes: usize,
}

#[async_trait]
pub trait Tool: Send + Sync {
    fn spec(&self) -> &ToolSpec;
    async fn call(&self, ctx: &ToolContext, args: Value) -> Result<Value, ToolError>;
}
```

Annotations **describe**; they never grant. They assume the worst by default (destructive, open-world, not idempotent)
until the author says otherwise. `idempotent` matters for recovery: a tool that was running when the process stopped is
run again only if it is idempotent, otherwise a person decides.

`ToolError` is `Retryable` (try again) or `Failed` (cannot succeed as it is).

A tool receives a `ToolContext`: the execution and call ids, the tenant, the grants, a cancellation token and the
workspace folder. It has no other access to the runtime.

## What the runtime does around a call

| Step | Detail |
|---|---|
| Register | `ToolRegistry::register` checks the id, the timeout, and that both schemas are valid JSON Schemas |
| Validate | Arguments are checked against `input_schema` before anything runs. The model gets the problems as an error |
| Authorise | The policy engine decides now. See [permissions](permissions.md) |
| Run | With `timeout_ms`; cancelling the execution stops the call. A tool that stops because of a cancel is reported as cancelled, not failed |
| Check | The result is checked against `output_schema` when there is one |
| Cap | A result over `max_output_bytes` becomes `{"truncated": true, "original_bytes": …, "preview": …}`. It is cut **before** it is stored, so JSON is never cut in the middle |

## The built-in tools

They exist to prove the architecture. Use `ranzip tools` to list them.

| Tool | Does | Care |
|---|---|---|
| `clock.now` | Current UTC time | read-only |
| `math.evaluate` | Arithmetic with `+ - * / % ^` and parentheses. A small parser: no `eval`, no variables, bounded length and depth | read-only |
| `text.stats` | Characters, words, lines | read-only |
| `notes.get` | Reads a note (per tenant) | read-only |
| `notes.put` | Saves a note (per tenant, 1000 at most, 4 KiB each) | **asks first** |
| `scratch.list`, `scratch.read`, `scratch.write` | The notebook the agents of one task share (64 notes, 8 KB each, 256 KB per tree; see [orchestration](orchestration.md#shared-notes)) | runs without asking |
| `workspace.list` | Lists a folder of the workspace (200 entries at most) | read-only |
| `workspace.read` | Reads a text file: the first 64 KiB, or from a byte `offset`, or `lines` lines from `start_line` (2000 at most, 400 if not said). A reply says where to go on (`next_offset`, `next_line`) and, for lines, how many the file has when it is under 32 MiB | read-only |
| `code.check` | Checks that a file of the workspace is well formed without running it: shell with `sh -n` / `bash -n`, Python with the parser, JavaScript with `node --check`, Ruby with `ruby -c`, PHP with `php -l`, JSON and TOML. The checker is chosen by the extension, the network is off and the files are read-only; a checker that is not installed is said so | read-only |
| `image.view` | Shows you an image file of the workspace (PNG, JPEG, WebP or GIF, 5 MB at most): a screenshot, a logo, a picture the person attached. The kind is read from the bytes, never from the name; a model that cannot read images is told one was there ([ADR-0107](adr/0107-images-in-messages.md)) | read-only |
| `workspace.search` | Finds files by name (`glob`) and lines of text in them (`pattern`, as text or a regular expression), only in files the run may read. It leaves out what git ignores, `.git`, links and files that are not text, reads at most 1 MiB of a file, and says when it stopped early (200 results, 20,000 files, 8 seconds) | read-only |
| `workspace.write` | Creates or replaces a file (256 KiB at most) | **asks first** |
| `workspace.edit` | Changes a text file (UTF-8, 1 MiB at most) by replacing a piece of text that is in it exactly once, or every one with `replace_all`; keeps the file's permissions and refuses to overwrite a change made meanwhile | **asks first** |
| `exec.run` | Runs one program with its arguments in the workspace (no shell), in the operating system's sandbox with no network, and returns its exit code and output; caches and build output go to a folder of their own | **asks first** (an approved envelope can name the commands) |
| `app.start` | Starts the application a work builds, in the same sandbox as every command (the copy's files, no network) with one more thing: one port of this computer's loopback, chosen by Ranzip and given to the program in `PORT` (and `HOST=127.0.0.1`). It waits until the program listens, and says what it printed when it does not. One application a work; it ends with the round. Needs `exec:browser` ([ADR-0108](adr/0108-loopback-sandbox-and-browser.md)) | **asks first**, lifted by a contained work that holds the right |
| `app.logs`, `app.stop` | The end of what the application printed and whether it still runs; end it and its browser | **asks first**, lifted like `app.start` |
| `browser.open` | Opens a page of the application (a path such as `/tickets`) in a browser that can reach nothing else, at a desktop or a mobile size, waits for it to settle and says what is on it: title, text, headings and the numbered controls. Also says what is broken: an exception nobody caught, a `console.error`, a request to the application that failed, a blank page. Anything the page asked of another address was refused and is listed | **asks first**, lifted like `app.start` |
| `browser.act` | Does one thing a person would do to the page last looked at: click or check a control by its number, type text, select an option, press a key. The model never sends a script | **asks first**, lifted like `app.start` |
| `browser.look`, `browser.close` | What the page shows now, with a picture of the window that a model that reads images sees; close the browser (the application keeps running) | **asks first**, lifted like `app.start` |
| `exec.fetch` | Prepares the dependencies of a project with a fixed command (`cargo fetch`, `npm ci --ignore-scripts`, …): the one step with the network on | **asks a person, always** |
| `exec.install` | Adds npm packages of the public registry to a project and installs them (`npm install --ignore-scripts`, packages checked as plain names and versions): the other step with the network on, with no install scripts | **asks first**; an approved envelope that holds `exec:install:npm` lifts it ([ADR-0100](adr/0100-installing-packages-inside-the-envelope.md)) |
| `web.search` | Searches the web with the service a person connected (Brave Search or Tavily): title, address and snippet of each result. The query leaves this computer, so the service's host has to be granted | read-only |
| `web.read` | Reads a web page as text (HTML turned into plain text) on a granted host, over HTTPS | read-only |
| `work.progress` | Records the activities of a piece of work (title, who has it, what it waits for) | for the coordinator of a work only |
| `work.ask` | Asks the person a question and ends the round; the next round starts with the answer. The answer is a person's, never the model's | for the coordinator of a work only |
| `work.deliver` | Hands over the work: a summary and the `call_id`s of the commands that prove it. The service checks that they are commands of this round that exited 0, and works out the diff itself | for the coordinator of a work only |
| `work.lesson` | Proposes a lesson for later work. It waits for a person's review in Memory | for the coordinator of a work only |
| `work.organise` | Arranges the agents of the work: each one's rank, class of model, who it reports to and what it is responsible for. Only agents the envelope names; it changes which model is chosen from the next round on, never what anyone may do | for the coordinator of a work only |
| `work.problem` | Records the problems a work found, each with a severity, an owner, a cause, a fix and a status. A problem is `verified` only with the call id of an `exec.run` of this round that ran after the fix and exited 0: the service reads that from its own record | for the coordinator of a work only |
| `work.prove` | Adds a proof that the built system meets acceptance criteria of `docs/requirements.md` (`R1.1` …) and runs it now: a command that has to exit 0, or a walk through the system (Ranzip starts it, opens a page in the browser that reaches nothing else, does the steps a person would, and looks for the words that show it worked). A page that throws, logs an error, fails a request of its own or is blank fails the proof. The coordinator cannot write a result: Ranzip runs the proof, keeps what happened, and runs every proof again on the tree it hands over ([ADR-0109](adr/0109-proof-at-hand-over.md)) | lifted by the envelope |
| `work.prove_screen` | Adds the proof that an approved screen (a file of `docs/screens/`) is in the built system and runs it now: the built page has to have every heading and four of five controls of the approved screen, and not be broken. Both pictures are kept for the person | lifted by the envelope |
| `review.diff` | Gives a reviewer what the work changed, prepared by the platform: the files with their lines and the patch as the copy stands now, the first 256 KB. An agent that wrote any of the work is refused | lifted by the envelope (`review:code`) |
| `review.verdict` | A reviewer's verdict on the tree as it stands now: approve, or changes with findings (severity, file, line, text). Findings become problems of the work; an author's verdict is refused; a hand-over needs an approving one of the tree being handed over ([ADR-0110](adr/0110-reviewer-is-not-the-author.md)) | lifted by the envelope (`review:code`) |
| `work.stage_done` | Before the build of a new system only: ends the stage of the requirements or of the screens. The service reads `docs/requirements.md`, `docs/plan.md` and `docs/screens/` from the copy and checks them; the work moves on only when they hold ([requirements and screens](requirements-and-screens.md)) | for the coordinator of a work only |
| `access.request` | Asks the agents above for access this run does not hold: the nearest one that holds it gives it, at once, and the answer is recorded as theirs. Never the run itself, never anything outside the work's envelope or the copy, never a send or an `exec.fetch` ([ADR-0103](adr/0103-permissions-without-interruption.md)) | in a contained work only; runs without asking |
| `agents.delegate` | Asks other agents for work in parallel: each task has its agent, its goal, and optionally a `weight` and, inside a work, `limits` (`steps`, `tool_calls`) that may be more or less than its share but never more than the run has left | runs without asking |
| `git.status`, `git.diff`, `git.log` | The repository of the workspace: branch, changed files, diff, latest commits | read-only |
| `git.branch`, `git.commit` | Creates or switches a branch; commits the named files | **asks first** |
| `git.push` | Sends one commit to a configured remote, never forced | **asks a person** |

### The workspace is a sandbox for paths

The file tools only touch the folder given as `--workspace` (per execution, never global). Two checks apply to every
call:

1. **The grant** must cover `workspace:<relative path>` for `read` or `write`.
2. **The path** must be relative, with forward slashes and no `..`, no drive letter, no backslash, no control
   characters, no names Windows reserves (`CON`, `NUL`, `COM0` to `COM9`, `LPT0` to `LPT9`, `CONIN$`, `CONOUT$`, the superscript forms, with or without an extension or spaces before it), none of the characters Windows does not allow in names (`< > " | ? *`), no name written like a short Windows name (`PROGRA~1`, which on some volumes is another file's name, `.ranzip` included), and not inside the reserved `.ranzip` folder (in any case: `.RANZIP` is the same folder on macOS and Windows). Nothing is **written** inside a `.git` folder, at any depth: git would run or obey it (reading there is allowed with a grant). After that the real
   path (following symbolic links) must still be inside the workspace. A link that points outside is not followed, and
   Ranzip will not write *through* a link. **A link inside the workspace is held to the place it leads to**: that place needs
   its own grant (`docs/shortcut` pointing at `private/notes.txt` is read only if `workspace:private/notes.txt` is granted
   too), and it cannot be a reserved one (a link to `.ranzip` is refused).

Writes go to a temporary file that is renamed over the target, so a crash never leaves half a file. The temporary file is
created new (anything already at its name, a link included, makes the write pick another name) and its name carries a number
nobody can guess, so two files with the same stem (`a.txt` and `a.md`) never share one. On Windows, where the rename is not instant
for others, a read that meets it asks again for a few milliseconds before it says there is a problem.

**A limit, stated plainly:** the real path is checked and then the file is opened, as two steps. Somebody who can change the workspace folder *at that very moment* (another program of
the same user, replacing a folder with a link between the check and the open) could redirect one call. Closing that gap needs `openat` and `O_NOFOLLOW` all the way down, which is not
portable to Windows; the workspace is a folder you gave the run, so this is documented rather than hidden. Do not point a run at a folder another program is writing to.

This is confinement of **paths**, not a code sandbox. The file tools run no code. Code runs only in the [sandbox](sandbox.md)
(`code.run`, JavaScript and Python in WebAssembly); no tool runs a command on the host, and one that did would need real isolation first.

## Git

The git tools use your installed git on the repository whose top folder is the workspace ([ADR-0054](adr/0054-git-tool.md)).
Grant them with `--allow-git BRANCH[:write]` (look, and with `:write` branch and commit) and `--allow-git-push REMOTE/BRANCH`,
or with the same words as agent access (`git:feat/*:write`, `git-push:origin/feat/*`); in the app, *New task › Workspace
folder*. Files also need `--allow-read` and `--allow-write`.

```bash
ranzip run "Fix the typo and push it" --workspace . --allow-read '*' --allow-write '*' \
  --allow-git 'fix/*:write' --allow-git-push 'origin/fix/*'
```

What a run may not read it is not shown. A push names a full commit hash and sends exactly that: if the branch moved after you
approved, nothing is sent; it is never forced. Repository hooks do not run. A repository whose own configuration could run a
program (a filter, `core.sshCommand`, a credential helper, an include…) is not used, with the setting named: move it to your
global configuration if it is yours. Worktrees and submodules whose git folder is outside the workspace are not used.

## Writing a tool

See [`examples/embed.rs`](../crates/ranzip-runtime/examples/embed.rs):

```rust
let mut spec = ToolSpec::new("email.send", "Send email", "Sends an email.", schema);
spec.annotations = ToolAnnotations { read_only: false, destructive: true, idempotent: false, open_world: true };
registry.register(Arc::new(SendEmail { spec }))?;
```

Guidance:

- Write the schema tightly (`required`, `additionalProperties: false`, `maxLength`). Validation is your first defence.
- Check resource permissions yourself when the resource is only known at call time, as the file tools do.
- Declare `idempotent` honestly. When in doubt, it is not.
- Keep results small and put the useful part first.
- Never put secrets in a result: the model will see it.
