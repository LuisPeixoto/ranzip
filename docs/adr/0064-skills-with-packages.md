# ADR-0064: Skills that need packages

Status: accepted (Phase 14). Amends [ADR-0025](0025-skills.md) and [ADR-0022](0022-wasm-sandbox.md).

## Context

A skill's scripts could use only the language's standard library ([ADR-0022](0022-wasm-sandbox.md)): a skill that reads a PDF or
draws a chart could not run. Packages come from public registries, and fetching and running them is running other people's code, so
it has to be exact, agreed to, checked and confined ([#113](https://github.com/LuisPeixoto/ranzip/issues/113)).

## Decision

- **Declared and pinned in `SKILL.md`.** `dependencies` lists one package per line. `ranzip skill lock` resolves each exact version
  on the Python Package Index or the npm registry (no other source) and writes the file's address, size and SHA-256. Everything the
  packages themselves need must be listed too: nothing arrives that the skill does not name. Only wheels and npm tarballs are used;
  nothing is built from source and no install script runs. The skill's content hash covers the list.
- **A person approves each version once.** The approval (schema 20) names the skill's hash, so a changed skill asks again. Approving
  fetches the files; a run never fetches. The app and the command line show the packages before asking.
- **Fetched through one pinned download** (`ranzip-net`): only from `files.pythonhosted.org` and `registry.npmjs.org`, redirects
  included, kept only when the size and SHA-256 match.
- **Checked at every use, unpacked per run.** Before a script runs, every file is hashed again and unpacked into a fresh folder that
  is deleted with the run, so nothing a run reads can have changed since it was checked.
- **The sandbox runs pure packages.** Python wheels (`-none-any`) are mounted read-only at `/packages/python` and put on the path.
  npm ES modules are mounted at `/packages/node_modules`, and a small module at the root of the guest for each name lets scripts
  `import "name"` (verified on the embedded QuickJS before deciding). The sandbox keeps no network and no write access to them.
- **Native code runs only in a container.** A Python script of a skill with a wheel built for one system runs in Docker or
  Podman: an image pinned by digest, no network, read-only system and mounts, no capabilities, the person's user, limits of memory,
  processes, time and output, and the container removed whatever happens. The image is fetched at approval. Without a container
  program the script is refused with the reason, never run unconfined. Mounted folders are resolved to their real paths first: a
  container in a virtual machine showed an empty folder for a path through a link.

## Security review

Escapes tried, each with a test:

- From inside a container: writing a mounted folder or the system, reaching the network, outliving the time limit
  (`ranzip-sandbox/tests/container.rs`), and the same network attempt through `skill.run` with a native wheel
  (`ranzip-agents/tests/skills.rs`). Both need `RANZIP_TEST_CONTAINER=1`, set on Linux CI.
- A tampered package file on disk, or one that never arrived: refused (`npm_packages_run_only_once_approved_and_exactly_as_pinned`).
- A script before approval, and an approval of a version other than the one shown: refused
  (`packages_are_approved_for_the_version_a_person_looked_at`).
- A zip or tar entry that climbs out of its folder, a link inside a tarball, a file larger than it may be: refused before anything is
  written outside the run's folder (`ranzip-agents/tests/packages.rs`).
- Files from any other host, or over plain HTTP: not fetched (`files_are_fetched_only_from_the_registries`); a registry answer
  that points elsewhere is refused when locking (`what_cannot_be_used_is_refused`).
- A dependency the skill does not list, an npm package with an install script, a tarball that does not match the registry's SHA-512:
  refused when locking (`ranzip-agents/tests/lock.rs`).
- The names a package could take over the sandbox's own folders (`work`, `skill`, `workspace`, `packages`, `std`, `os`): refused.

Not covered: the registries themselves are trusted for what a version contains at the time it is locked (the lock pins it from then
on); a person approving does not read the package's code.
