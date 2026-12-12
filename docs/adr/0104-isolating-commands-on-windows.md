# ADR-0104: Isolating commands on Windows

Status: proposed (Phase 23). Related: [ADR-0094](0094-commands-and-the-isolated-copy.md), [ADR-0103](0103-permissions-without-interruption.md).

## Context

[ADR-0103](0103-permissions-without-interruption.md) lets any command run inside the copy of a work without asking, but only where the operating system really confines the process to its copy with the network off. macOS (Seatbelt)
and Linux (Landlock, kernel 5.13 or later) do; Windows has no confinement in the program today, so there `exec.run` stays person-only and a work asks before each command. The promise "one approval, no interruption" is therefore not
made on Windows until a real isolation exists. This ADR proposes how to build it. Nothing here is implemented.

## Options

1. **AppContainer** (a low-integrity, capability-less token). One AppContainer profile per work; an ACL that grants the profile access to the copy folder and the sandbox's scratch folders only; no `internetClient`,
   `privateNetworkClientServer` or other network capabilities, so there is no network; the existing job object keeps the limits and kills the process tree. No admin rights, no extra install, works on Windows 10 and 11, files and
   network are enforced by the kernel. Cost: the toolchains must be readable by the profile (read ACEs on the Rust, Node, Python and Git folders, as on macOS where `.rustup` and friends are allowed read-only), and some tools
   dislike running without a profile folder; a mapping of the home folders is needed.
2. **WSL2.** Run the command in a distribution with Landlock where the kernel allows it, with the copy mounted. Strong and reuses the Linux path, but needs WSL2 installed and enabled, and file access across the boundary is slow.
3. **Windows Sandbox / a container.** Heaviest, needs Windows Pro or Enterprise, and starts slowly.

## Proposal

Build option 1 as `ranzip_sandbox::confine` for Windows and make the probe say `true` only when the profile was created, the ACL applied and a command seen to run with no network and no access outside the copy. Offer option 2 as an
opt-in for people who have WSL2. Until the probe answers `true`, nothing changes: commands ask. The probe, not the operating system's name, keeps deciding.

## Acceptance

A Windows CI job runs the confinement tests that macOS and Linux already run (a file outside the copy cannot be read or written, a connection cannot be opened, a child process dies with the run, the toolchains work) and the
end-to-end test of [ADR-0103](0103-permissions-without-interruption.md) without a skip.

## Consequences

Windows people get the same promise as the others, from the same probe. Until then the work says, at its start, that commands will ask, and why.
