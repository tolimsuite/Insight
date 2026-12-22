# Pull Request Rules

These rules apply when drafting or creating a pull request.

## Language

- Write the pull request title and body in English.
- Use a single-line Conventional Commit subject for the title, following `.agents/rules/commit.md`.

## Content

- Describe what changed, the affected modules, verification performed, and any deployment or
  migration step.
- Report only checks that were actually run.
- Keep the pull request focused on one problem.

## Merging

- Keep the main branch linear. Merge with rebase, or with squash when the branch carries fixups
  or review noise. Never merge with a merge commit.
- Do not use `gh pr merge --merge`, and do not merge the base branch into a pull request branch
  to update it. Rebase the branch onto the latest main instead.
- Resolve conflicts on the branch, push, wait for every required check to pass, and then merge.
- Delete the head branch after the merge; do not leave stale local or remote branches.
- Do not repair history with a force push after the fact. Keep the merge linear from the start
  and verify the result with `git log --first-parent`.