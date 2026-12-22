# Changelog and Release Note Rules

These rules apply whenever changing changelog files or published GitHub release notes. Insight
has no changelog or release workflow yet; create one only when the user explicitly asks.

## Categories

Organize every released version under these categories, in this order; omit a category when it
has no entries:

- `新增功能` / `New Features`
- `体验优化` / `Improvements`
- `问题修复` / `Bug Fixes`
- `其他变更` / `Chores`

- `CHANGELOG.zh.md` uses the Chinese headings above; `CHANGELOG.md` uses the English headings
  above. Keep both files synchronized entry by entry.
- Put user-visible capabilities under New Features, usability and workflow improvements under
  Improvements, defect and security fixes under Bug Fixes, and tests, migrations, build/deployment
  changes, and other maintenance under Chores.
- Published GitHub releases are bilingual: a `[中文](#cn-vX) | [English](#en-vX)` navigation
  line, Chinese section first, English section second, and a final `Full Changelog: <compare URL>`
  line.
- Generate release note bodies from the changelog files; do not hand-write divergent notes.
- When an existing published release must be corrected, update the changelog files first and
  then run `gh release edit <tag> --notes-file <generated-file>` for every affected tag.
- Never send test notifications or other external messages from local development unless the
  user explicitly asks.
