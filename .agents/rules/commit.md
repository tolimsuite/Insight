# Commit Rules

These rules apply whenever an agent stages or commits changes in this repository.

## Authorization

- Commit only when the user explicitly asks.
- Never push, open a pull request, change a remote ref, amend, rebase, or otherwise rewrite
  history unless the user separately asks.
- Use the `commit` skill (`.agents/skills/commit/SKILL.md`) to execute the commit workflow.

## Branch Workflow

- Commit on one dedicated feature branch per related line of work, never directly on the main
  branch.
- Keep using the current feature branch for incremental commits. Do not create a new branch for
  each commit or sub-task.
- Check the current branch with `git branch --show-current` before staging.
- Create a branch only when starting an unrelated feature or after the current branch is merged,
  using an explicit branch name such as `feat/<short-subject>` or `refactor/<short-subject>`.
- Create the branch from the current `HEAD` so existing work moves with it.
- Do not rename, delete, or rewrite an existing branch unless the user asks.

## Commit Shape

Use a single-line Conventional Commits subject:

```text
<type>: <subject>
<type>!: <subject>
```

The `!` immediately after the type marks a breaking change. Use one of `feat`, `fix`,
`refactor`, `docs`, `test`, `build`, `ci`, `perf`, `style`, or `chore`.

Examples:

```text
feat: add notification provider retry controls
fix: keep the session cookie on gateway redirects
refactor: consolidate repository storage providers
docs: add the Consul configuration guide
```

The complete commit message must be one line that:

- uses lowercase English and imperative mood;
- is at most 72 characters;
- has no trailing period or commit scope.

Do not add a body, change list, or extra trailers.

If the execution environment appends a mandatory attribution trailer, allow only that trailer.

## Change Boundaries

- One commit must contain one coherent change. Split unrelated edits into separate commits.
- Stage only intended paths and hunks. Do not use `git add -A`, `git add .`, or `git commit -am`.
- Never stage secrets, credentials, certificates, local environment files, build output,
  editor-generated files, lockfile noise, or generated files that were not intentionally
  regenerated.
- Do not use, pop, apply, drop, or modify a stash unless the user explicitly instructs it.
- Put migration or impact details in the pull request or task summary, not the commit message.

## Required Checks

Before committing:

- Confirm the staged change is coherent and belongs to the current task.
- Run the repository's documented verification command when source, resource, or build files
  change. If no verification command exists yet, state that and do not pretend it ran.
- Run `git diff --check` and `git diff --cached --check`.
- Confirm `git status --short` and `git diff --cached --stat` contain only intended paths.
- Review the staged diff for secrets and unintended generated files.

If any check fails, fix the issue or stop and report it. Do not bypass hooks or commit around a
failed check.