## What changed


## Why


## How was this tested

- [ ] `cargo fmt --all -- --check` passes
- [ ] `cargo clippy --locked --workspace --all-targets -- -D warnings` passes
- [ ] `cargo test --locked --workspace` passes
- [ ] All 13 feature combinations in `CONTRIBUTING.md` pass `cargo check --locked` (8 robot, 5 tools)
- [ ] `cargo test --locked -p rust_tools_suite --no-default-features --features cli` passes

## i18n checklist (if touching UI/views)
- [ ] New user-visible strings go through `Tr::key(lang)` (robot) or `lang.tr("中文","English")` (tools)
- [ ] No raw Chinese in `Language::En` arms, no raw English in `Language::Zh` arms
- [ ] hint_text / on_hover_text are bilingual

## Error handling checklist (if touching error types)
- [ ] New errors use `AppError`/`AppResult` (robot) or `ToolError`/`ToolResult` (tools), not `String`
- [ ] UI-facing error text stripped of Display prefix if needed (`ui_err_text()`)

## Release checklist (if bumping version)
- [ ] `scripts/workspace-governance.json` required-files list is current
- [ ] `rusktask release-notes validate --file release_notes/RELEASE_NOTES_vX.Y.Z.md --mode release` passes
- [ ] `release_notes/RELEASE_INDEX.md` updated via `rusktask update-release-index`
