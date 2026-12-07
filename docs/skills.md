# Skills

A **skill** is a folder that teaches an [agent](agents.md) how to do one kind of task: a `SKILL.md` with a name, a description and
instructions, plus any files it refers to (references, templates, scripts). Ranzip reads the open **Agent Skills** format, so a
skill written for another tool imports as it is. The design is in ADR [0025](adr/0025-skills.md).

```
citing-sources/
├── SKILL.md            # required: front matter (name, description) and the instructions
└── references/
    └── checklist.md
```

```markdown
---
name: citing-sources
description: "How to cite sources in an answer. Use whenever an answer states facts that came from a page or a paper."
license: MIT
---

# Citing sources
…
```

## What the model sees

Only each pinned skill's **name and description**, as an index in the instructions. When the task fits one, the model calls
**`skill.load`** and gets the full instructions and the list of files; **`skill.read`** returns one text file (up to 256 KB);
**`skill.run`** runs a `scripts/*.py` or `scripts/*.js`. The skill tools are read-only, and see **only the skills pinned to that run**,
so an agent cannot reach a skill it was not given.

## Scripts run in the sandbox, and only there

`skill.run` uses the [code sandbox](sandbox.md): WebAssembly, no network, limits on memory and time, the skill's own folder mounted
read-only at `/skill`, the standard library and the [packages](#packages) the skill declares. It needs `code:python` or `code:javascript` in
the agent's access. A skill script cannot see the workspace: to run code on a
workspace file, the agent reads the script with `skill.read` and runs it with `code.run_in_workspace`, or passes text as `stdin`.

## Packages

A skill may declare the packages its scripts import, one per line, in `SKILL.md`:

```yaml
dependencies:
  - pypi pypdf==5.1.0
  - npm nanoid==5.0.9
```

`ranzip skill lock FOLDER` looks each exact version up (the Python Package Index and the npm registry only) and rewrites the list with
each file, its size and its SHA-256. It refuses a package whose own dependencies are not listed (and says which to add), a Python
package with no wheel (nothing is built from source), an npm package that runs a script when installed, and a tarball that does not
match the registry's SHA-512. An imported skill must be locked.

**A person approves the list before anything runs**: `ranzip skill show NAME` lists the packages, and `ranzip skill approve NAME` (or the
app) asks, fetches the files into `<data>/packages/`, and records the agreement for exactly that version of the skill: a new version
asks again. Each file is checked against its pin every time it is used, and unpacked into a fresh folder for each run.

| | |
|---|---|
| Python | Wheels for any computer (`-none-any`) run in the sandbox, importable as usual. A wheel with native code runs the script [in a container](#native-packages-run-in-a-container) |
| npm | ES modules only, imported by name (`import { nanoid } from 'nanoid'`); no CommonJS, no subpath imports (`pkg/sub`), no Node built-ins |
| Limits | 30 packages, 50 MB a file, 200 MB and 10,000 files unpacked, 40 MB an unpacked file |

### Native packages run in a container

A Python script of a skill that declares a package with native code runs in **Docker, else Podman**, instead of the sandbox: Python
3.12 from an image pinned by digest, **no network**, a read-only system, no capabilities, the skill and its unpacked packages mounted
read-only, a small `/tmp`, as your own user, 512 MB of memory and 25 seconds. `lock` pins the wheel for each of x86-64 and ARM64 and
the one for the container's processor is used. `ranzip skill approve` also fetches the image, so a run never downloads it. Without
Docker or Podman the script is refused with the reason; the skill's JavaScript scripts still run in the sandbox.

## Import

`ranzip skill import PATH` takes a folder (whose name must equal the skill's `name`) or a `.zip`. In the app: open an agent, *Skills* tab, *Import a folder*.

| Rule | Limit |
|---|---|
| Files per skill | 200 |
| Total size | 10 MB |
| One file | 2 MB |
| `SKILL.md` | 100 KB |
| Folder depth | 8 |
| Symbolic links, absolute paths, `..` | refused |
| `name` | ASCII, kebab-case, up to 64 characters, equal to the folder name |
| `description` | 1 to 1024 characters |

Junk files (`.DS_Store`, `.git`) are skipped. The import is atomic: a temporary folder, then a rename. The header is read with a
strict YAML subset: no anchors, aliases, tags or several documents, at most 16 KB and 4 levels deep. Keys Ranzip does not know are
noted, not refused. Quote a `description` that contains a colon.

`allowed-tools` in a skill is **shown to you and never granted**: a skill cannot give itself permissions.

## The library

Skills live in `<data>/skills/<sha256>/`, named by the hash of their files (sorted `path`, size and SHA-256 lines), so the same content
is stored once and an agent that **pins** `name@sha256:…` always gets exactly the files it was tested with. Changing a skill makes a
new hash; an agent moves to it when you attach the new one (*Use newer* in the app), which saves a new agent version.

The files are checked against that hash **every time a run uses the skill** (loading it, reading a file, running a script): a changed, added or missing file, a compiled
`.pyc` among them, refuses the skill and says so. Importing it again writes it back.
`ranzip skill gc` deletes only folders that no agent version and no current skill refers to, and the package files no kept skill names.

## Ready-made skills

Some [ready-made agents](agents.md#ready-made-agents) come with one: `citing-sources` (researcher), `review-checklist` (code reviewer), `csv-profiling` (data analyst,
with a Python script that profiles a CSV from text or a file), `delegating-well` (research lead) and `plain-style` (writer).
