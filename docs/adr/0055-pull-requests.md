# ADR-0055: Pull requests, from runs and from workflows

Status: accepted (Phase 12). Builds on [ADR-0021](0021-integrations-and-grants.md) and
[ADR-0035](0035-people-steps-and-unattended-actions.md).

## Context

With the [git tools](0054-git-tool.md) a run can push a branch; opening the pull request and reading or commenting on its
changes were missing, and workflows had no way to open one.

## Decision

- Both forges get: open (`github.create_pull_request`, `gitlab.create_merge_request`), read the changed files with their diffs
  (`github.pull_request_files`, `gitlab.merge_request_changes`) and comment on a line (`github.review_comment`,
  `gitlab.merge_request_note`). The commit a line comment is about is read from the pull request itself.
- A workflow **Pull request** step opens one. The repository and the branch to merge into are written in the step; the head
  branch, title and description may use `{{…}}`. It asks first unless confirmed when publishing.

## Security review

- Writing needs `write` on the repository and asks; reading needs `read`.
- Branches are branches of the same repository (`owner:branch` of a fork is refused), and paths of line comments are relative,
  without `..`.
- **Data cannot choose where a published step writes**: `{{…}}` in the repository or the target branch is refused when the
  workflow is saved, and a repository with `*` never becomes a grant.
- The diffs a model reads are other people's text: they are tool results like any other, never instructions to Ranzip.
- Tried against mock services (`crates/ranzip-integrations/tests/forge.rs`, `crates/ranzip-workflows/tests/engine.rs`). **No
  pull request was opened on a real repository.**
