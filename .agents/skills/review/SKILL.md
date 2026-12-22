---
name: review
description: "Review changes against repository rules and the originating spec. Covers working-tree pre-commit reviews and two-axis diff reviews since a fixed point (commit, branch, tag, or merge-base), with optional parallel sub-agents and verification. Use when the user asks for a code review, a pre-commit quality gate, or \"review since X\"."
---

# Review

Use this skill when the user asks for a code review or a pre-commit quality gate. Do not modify
files unless the user separately asks for fixes.

The review has two independent axes. A change can follow every standard but implement the wrong
thing, or match the spec while breaking conventions; report them separately so one cannot mask
the other.

- **Standards** — does the change follow this repository's documented coding standards?
- **Spec** — does it faithfully implement the originating issue or spec?

## 1. Define the Scope

If the user names a fixed point (commit SHA, branch, tag, merge-base, `main`, `HEAD~5`, etc.),
review the diff since it. Capture the commands once:

```bash
git rev-parse <fixed-point>
git diff <fixed-point>...HEAD
git log <fixed-point>..HEAD --oneline
```

Use the three-dot diff so the comparison is against the merge-base. Confirm the ref resolves and
the diff is non-empty before reviewing.

If the user did not name a fixed point, review both staged and unstaged working-tree changes:

```bash
git status --short
git diff --stat
git diff --cached --stat
```

Read the applicable rule files before judging the changes:

- `.agents/rules/tech-stack.md`
- `.agents/rules/code-style.md`
- `.agents/rules/vision.md`
- `.agents/rules/redis.md`
- `.agents/rules/messaging.md`
- `.agents/rules/object-storage.md`
- `.agents/rules/api-docs.md`
- `.agents/rules/web.md`
- `.agents/rules/api-routing.md`
- `.agents/rules/error-handling.md`
- `.agents/rules/defensive-programming.md`
- `.agents/rules/security.md`
- `.agents/rules/authentication-session.md`
- `.agents/rules/encryption.md`
- `.agents/rules/database.md`
- `.agents/rules/testing.md`
- `.agents/rules/frontend-ui.md` (only when a frontend exists)
- `.agents/rules/comment.md`
- `.agents/rules/commit.md`

Read only the rules that apply to the changed files. Also read any other checked-in documentation
that applies, such as README or contribution docs.

### Find the spec source

Look for the originating spec, in this order:

1. Issue references in the user's request or commit messages (`#123`, `Closes #45`, etc.).
   This repository has no issue-tracker integration; ask the user for the issue text or path
   rather than fetching external systems without consent.
2. A path the user passed as an argument.
3. A spec file under `docs/`, `specs/`, or `.scratch/` matching the branch name or feature (note
   `docs/` is git-ignored here).
4. If nothing is found, ask the user where the spec is. If they say there isn't one, skip the
   Spec axis and state "no spec available".

## 2. Inspect the Change

### Standards axis

Review correctness, not formatting preferences:

- Does the change satisfy the requested behavior and preserve existing contracts?
- Are error, null, transaction, concurrency, and security boundaries correct?
- Are new dependencies and abstractions justified by a present need?
- Do tests cover the changed behavior and important failure paths?
- Are secrets, generated files, temporary files, or unrelated edits included?
- Do comments follow the comment rule, and did any non-source file gain a comment?

On top of the repository's documented rules, the Standards axis also carries this **smell
baseline** (Fowler, _Refactoring_, ch.3). Two rules bind it:

- **The repo overrides.** A documented repo standard always wins; where it endorses something
  the baseline would flag, suppress the smell.
- **Always a judgement call.** Each smell is a labelled heuristic ("possible Feature Envy"),
  never a hard violation. Skip anything tooling already enforces.

Each smell reads *what it is* → *how to fix*; match it against the diff:

- **Mysterious Name**: a function, variable, or type whose name doesn't reveal what it does or holds. → rename it; if no honest name comes, the design's murky.
- **Duplicated Code**: the same logic shape appears in more than one hunk or file in the change. → extract the shared shape, call it from both.
- **Feature Envy**: a method that reaches into another object's data more than its own. → move the method onto the data it envies.
- **Data Clumps**: the same few fields or params keep travelling together (a type wanting to be born). → bundle them into one type, pass that.
- **Primitive Obsession**: a primitive or string standing in for a domain concept that deserves its own type. → give the concept its own small type.
- **Repeated Switches**: the same `switch`/`if`-cascade on the same type recurs across the change. → replace with polymorphism, or one map both sites share.
- **Shotgun Surgery**: one logical change forces scattered edits across many files in the diff. → gather what changes together into one module.
- **Divergent Change**: one file or module is edited for several unrelated reasons. → split so each module changes for one reason.
- **Speculative Generality**: abstraction, parameters, or hooks added for needs the spec doesn't have. → delete it; inline back until a real need shows.
- **Message Chains**: long `a.b().c().d()` navigation the caller shouldn't depend on. → hide the walk behind one method on the first object.
- **Middle Man**: a class or function that mostly just delegates onward. → cut it, call the real target direct.
- **Refused Bequest**: a subclass or implementer that ignores or overrides most of what it inherits. → drop the inheritance, use composition.

### Spec axis

When a spec is available, report:

- requirements the spec asked for that are missing or partial;
- behaviour in the diff that wasn't asked for (scope creep);
- requirements that look implemented but where the implementation looks wrong.

Quote the spec line for each finding. If the spec is missing, skip this axis and say so.

### Parallel sub-agents

Both axes can run as parallel sub-agents so they don't pollute each other's context. For a
non-trivial diff, use the DSH `subagent` tool (or another available sub-agent facility).

**Standards sub-agent prompt** should include:

- The full diff command and commit list.
- The list of standards-source files, plus the smell baseline above pasted in full (the
  sub-agent has no other access to it).
- The brief: "Report, per file/hunk where relevant, (a) every place the diff violates a
  documented standard: cite the standard (file + the rule); and (b) any baseline smell you spot:
  name it and quote the hunk. Distinguish hard violations from judgement calls: documented
  standard breaches can be hard, but baseline smells are always judgement calls, and a
  documented repo standard overrides the baseline. Skip anything tooling enforces. Under 400
  words."

**Spec sub-agent prompt** should include:

- The diff command and commit list.
- The path or contents of the spec.
- The brief: "Report: (a) requirements the spec asked for that are missing or partial; (b)
  behaviour in the diff that wasn't asked for (scope creep); (c) requirements that look
  implemented but where the implementation looks wrong. Quote the spec line for each finding.
  Under 400 words."

If the spec is missing, skip the Spec sub-agent and note this in the final report.

## 3. Run Verification

Run the relevant checks and record their actual results:

- the repository's documented verification command;
- `git diff --check` and `git diff --cached --check`.

If no verification command exists yet, state that instead of claiming a pass. Do not claim a
check passed if it was skipped or failed.

## 4. Report

Lead with findings, ordered by severity:

- `P0`: correctness, security, data loss, or a broken build.
- `P1`: likely bug, missing test coverage for changed behavior, or rule violation.
- `P2`: maintainability concern or concrete suggestion.

For each finding, include the file and line, the problem, its impact, and the expected fix.
Avoid comments that merely restate style preferences not defined by the rules.

When both axes were reviewed, present the two reports under `## Standards` and `## Spec`
headings, verbatim or lightly cleaned. Do **not** merge or rerank findings across the axes.
Within each axis, order by severity. End each axis with a one-line summary: total findings and
the worst issue in that axis (if any). Do not pick a single winner across axes.

If there are no findings, say so and list residual risks. End with the verification commands
that were run and their results.

## Attribution

The two-axis review workflow and the smell baseline adapt the MIT-licensed `code-review` skill
by Matt Pocock. See `references/code-review-LICENSE` and `references/code-review-SOURCE.json`.
