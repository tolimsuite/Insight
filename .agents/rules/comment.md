# Comment Rules

These rules apply whenever a comment is added, changed, or reviewed.

## Scope

- Comments belong in Rust source files. Rust doc comments (`///` for items and `//!` for
  modules) are documentation and should be used for public APIs.
- Do not add comments to SQL, JSON, or generated files. Comments in manifests and configuration
  are allowed only when they record a non-obvious constraint that cannot live elsewhere; keep
  them short.
- Existing comments outside source code are not permission to add more; do not copy them into new
  files.
- This rule applies to new and changed code. Do not mass-rewrite untouched files.

## Format

- Default to no inline comment. Add one only when the code cannot express the why by itself.
- Use `//` for inline comments, `///` for item documentation, and `//!` for module
  documentation. Place the comment directly above the item or statement it explains.
- Do not use block comments, banners, separators, disabled code, or decorative runs.
- Keep one idea per comment. If the idea needs a paragraph, improve the code or move the
  explanation to the change description.

## Content

- Explain why the code exists, the constraint it preserves, or the failure it prevents.
- Do not restate what a clear name already says.
- Update or delete a comment when the code changes; stale comments are defects.
- Do not leave commented-out code. Delete it; version control keeps the history.
- A `TODO` or `FIXME` is allowed only when it names a tracked task and a concrete reason the work
  cannot be completed now.
- Do not add generated, boilerplate, or author-tag comments.

## Generated-code exemption

- Files emitted by code generators may keep the comments the generator emits.
- The exemption covers only generated files as emitted. Do not hand-edit generated files to add
  comments, and prefer regenerating over editing them.

## Review

- When a change adds a comment, confirm it explains a non-obvious why and cannot be replaced by a
  clearer name or structure.
- Inspect the diff for comment additions in non-source files and remove them.
