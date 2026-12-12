# ADR-0094: Commands and the isolated copy

Status: accepted (Phase 19); in a `contained` work any command runs in the copy ([ADR-0103](0103-permissions-without-interruption.md)), where the confinement is seen to work. Related: [ADR-0092](0092-work-and-its-rounds.md), [ADR-0093](0093-the-envelope-and-the-policy.md), [ADR-0050](0050-sandbox-of-local-mcp-servers.md).

## Context

Agents that do real work need to run programs (tests, builds) and change files, and a person needs the result without their own folder being touched. The sandbox
that already confines local MCP servers (Seatbelt on macOS, Landlock and seccomp on Linux, a job object on Windows) lived inside `ranzip-mcp`.

## Decision

- **The confinement moved to `ranzip-sandbox`** (`confine::Native`) without a change of behaviour, and gained **own folders** (the copy, its temp and its caches are
  writable after the private folders are denied, and validated), **toolchains** (read-only, per-work `CARGO_HOME` and target folder), a cleared environment, a process
  group that is killed with its children, `(deny signal)` on macOS, and `.git` of the copy sealed where the system can enforce it. `ranzip-mcp` re-exports it.
- **`exec.run`** takes a program and arguments, never a shell: the program is a name found on the system path or a file inside the workspace; `cwd` is a folder of the
  workspace; the command line is at most 600 characters, so a person can read all of it before approving; output and time are bounded and redacted; at most four run
  at once. The result carries the exit code and a call id, which is the evidence. A tool that cannot be confined says so and is not offered as unattended.
- **`exec.fetch`** prepares dependencies with one fixed command (`cargo fetch`, `npm ci --ignore-scripts`, …) and is the only step with the network on. It is `open_world` and
  **always asks a person**; it refuses a project whose files would make the fetch run something else.
- **The copy is a local clone, not a `git worktree`** (a change from the plan, and the reason): `Repo::open` refuses linked worktrees because their `.git` is a file pointing
  out of the folder, and a worktree shares config, hooks and objects with the repository it came from. The copy is made with `git clone --no-local --no-checkout --no-tags`
  from `HEAD`, the origin is removed and a new branch `ranzip/work-<name>-<id>` is cut. It is opened with no global or system config, no attributes file and replacement refs off,
  and refused when it has alternates, shallow or graft files, a nested `.git`, or a dangerous config key.
- **Delivery is a fetch into a private ref**, checked with `fsck`, then a create-only `update-ref` of the one tip a person looked at; a branch that moved since is not delivered.
  Nothing is merged or pushed. Discarding removes the copy only if it is inside Ranzip's copies folder and has a `.git`.
- **A copy starts from the last commit.** Uncommitted changes of the person are not in it, and the plan card says so.

## Consequences

- The person's folder is never written, and the worst a hostile repository can do is bounded by the copy, no network, and the envelope.
- Known limits (issues): `/proc` is readable on Linux; `setsid` escapes the process group; the network is all-or-nothing during a fetch (the local network is reachable); there are
  no resource limits on a command; `.git` is sealed only on macOS (elsewhere hooks are removed after each run); a command that a build script makes dangerous is contained by the sandbox, not
  prevented by the list.
