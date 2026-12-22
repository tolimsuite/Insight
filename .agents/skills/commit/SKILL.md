---
name: commit
description: Stage and create a Conventional Commit when the user explicitly asks to commit changes in this repository.
---

# Commit

Execute this workflow only after the user explicitly asks to commit. Read
`.agents/rules/commit.md`, `.agents/rules/comment.md`, and `.agents/rules/testing.md` first.
The commit rule contains the authoritative message format and commit boundaries.

## 1. Inspect the Worktree

Run:

```bash
git status --short
git diff --stat
git diff --cached --stat
```

Inspect the relevant unstaged and staged diffs. Identify the coherent changes that belong to the
requested task and leave unrelated changes out. If the scoped work contains multiple independent
changes, commit them separately. If a boundary cannot be separated safely, stop and ask instead
of including unrelated work.

Treat changes that were already staged as user-owned. Do not unstage or overwrite them. Because
`git commit` includes the entire index, stop and ask when pre-existing staged changes are outside
the requested commit.

## 2. Validate

Skip generated output and files ignored by Git. Run the repository's documented full
verification command before committing; skip it only when the user explicitly waives testing.
Report failures instead of bypassing them. Also run:

```bash
git diff --check
git diff --cached --check
```

If a required check fails, fix the cause when it is within scope; otherwise stop and report the
failure. Do not bypass Git hooks.

## 3. Stage Intentionally

Stage explicit paths, for example:

```bash
git add -- path/to/file
```

For files containing both intended and unrelated hunks, stage only the intended hunks. Use
`git add -p` when interactive selection is available; otherwise generate a filtered patch and
apply it with `git apply --cached`. Do not use `git add -A`, `git add .`, or `git commit -am`.

Then verify the index:

```bash
git status --short
git diff --cached --check
git diff --cached --stat
git diff --cached
```

Confirm there are no secrets, local configuration files, build artifacts, temporary files, or
unrelated changes in the staged diff. Review staged diffs for comment additions that violate
`.agents/rules/comment.md`. If the change is non-trivial, use the `review` skill before creating
the commit.

## 4. Create the Commit

Write one single-line subject that follows `.agents/rules/commit.md`:

```text
<type>: <subject>
<type>!: <subject>
```

Keep the complete message to one line and at most 72 characters. Use lowercase English,
imperative mood, and no trailing period. Do not add a body, change list, or extra trailers. If
the environment appends a mandatory attribution trailer, allow only that trailer.

Create the commit without bypassing hooks:

```bash
git commit -m "<subject>"
```

If multiple coherent changes were requested, repeat the inspect, validate, stage, and commit
steps for each one. Do not amend an existing commit unless the user explicitly asks.

## 5. Verify and Report

Confirm the result:

```bash
git log -1 --format='%h %s'
git status --short
```

Report the commit hash and subject, state whether the worktree is clean, and mention any
remaining unstaged or untracked changes. Never push or update a remote ref.