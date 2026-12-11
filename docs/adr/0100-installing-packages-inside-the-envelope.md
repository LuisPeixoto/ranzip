# ADR-0100: Installing packages inside the envelope

Status: accepted (Phase 22). Related: [ADR-0093](0093-the-envelope-and-the-policy.md), [ADR-0094](0094-commands-and-the-isolated-copy.md), [ADR-0083](0083-agent-permissions.md).

## Context

`exec.fetch` prepares the dependencies of a project with a fixed command (`npm ci --ignore-scripts`, `cargo fetch --locked`, …). It needs a lock file that already exists, it always waits for a person, and no envelope lifts it. That
is right for a project that exists. It makes a new project impossible: agents that build an application from nothing must add packages and make the lock file, and a person who answers every call cannot follow a build of hours.

## Decision

- A new tool, **`exec.install`**, adds named packages to an npm project and installs them: `npm install --ignore-scripts --no-audit --no-fund --registry=https://registry.npmjs.org/ [--save-dev] <packages>`, in the copy's
  sandbox with the network on. With no packages it installs what `package.json` lists, and makes the lock file when there is none. `exec.fetch` is not changed: it still asks a person every time.
- A call is lifted by an envelope **only** when the envelope's access holds `exec:install:npm` and the arguments pass one strict check, shared by the policy and the tool (`ranzip_core::envelope::install_request`). The access entry is part
  of the envelope hash, so a person approves it with the plan step that starts the work, and widening it later is a new approval.
- The check accepts only names the registry has (lower case, optionally `@scope/`) and a plain version, range or tag after one `@`. It refuses everything that points somewhere else: addresses, `git+…`, `github:…`,
  `user/repo`, `file:`, `link:`, `npm:` aliases, paths, anything that starts with `-`, spaces in names, more than 32 packages, any argument the tool does not take, and any package manager but npm. A call the check refuses
  asks a person, as before, and the tool refuses it too.
- It is the **only** tool that reaches the network and that an envelope may lift (`LIFTED_OPEN_WORLD`); every other tool that reaches outside still asks. The policy lets an envelope lift a tool that reaches outside only when it is on that
  list, and never one only a person may approve.
- A project whose `.npmrc` names a registry, a proxy, a certificate setting, credentials, a prefix, another configuration file, a script shell or node options is refused, and settings a command left in the folder of caches are
- **The files npm reads, not only the folder it was given.** npm takes its settings and its dependencies from the project's own folder (the nearest one with a `package.json`), and installs everything `package.json` and the lock file list, not only the packages asked for. A review found that a `.npmrc` written at the root, with the call run from a sub-folder, went unseen, and that a dependency written as an address, a git repository, `user/repo`, an alias, a `link:` or a path would be fetched without any check of the package names. The call now refuses when any folder from the one named up to the root of the workspace has such a `.npmrc`, when the project's `package.json` names (in dependencies, dev, optional, peer, overrides or resolutions) anything but a plain version, range or tag, or when its lock file has a `resolved` address outside `https://registry.npmjs.org/`.
  removed before the network is used.
- Install scripts never run (`--ignore-scripts`), so a dependency cannot run code at install time. Code from a dependency runs later, in `exec.run`, which has no network and is confined to the copy.

## Security review

- **Prompt injection.** A model's text, a file or a tool result cannot widen what is allowed: the right is in the envelope a person approved, the arguments are re-checked by the tool, and what is not a plain package asks.
- **Supply chain.** A model can still name a real but malicious or mistaken package. What bounds it: no install scripts, no network while tests run, the confinement of files, a lock file that is part of the diff the person reviews before
  delivering, and the registry fixed to the public one. It is not a defence against a malicious package that runs when the application starts; reading the lock file and the diff is the person's part.
- **Network.** The sandbox turns the network on for the whole process, all or nothing, as `exec.fetch` does. The registry is fixed by a flag, but a package manager can still be told to reach elsewhere by what the project's own files say; the `.npmrc` refusals narrow that, not remove it.
- **Escalation of rights.** The tool has no extra permission beyond `exec:install`, which only this access entry grants. A child agent gets it only if its own agent has it, so grants still only shrink down a tree.
- **Refusals are tested**: every form above, an envelope without the right, a different package manager, `exec.fetch` and other tools that reach outside under the same envelope, and `.npmrc` settings.

## Consequences

- A new project can get its dependencies without a person at every call, after one approval that says so.
- Only npm. Other ecosystems keep `exec.fetch` and a lock file made by a person. Adding one needs its own check and review.
- A package that needs an install script (native modules) cannot be installed this way.
