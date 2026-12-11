# Shared Rex Templates Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking. The invoking jam:take workflow overrides execution: its implementer agents run these tasks, and the factory handles commits and verification.

**Goal:** Create reusable Rex environments from external JSON templates and put keyboard focus on a named pane.
**Architecture:** Resolve optional template file references from existing repo configuration, parse templates into a validated model, and expand that model into session-scoped Rex CLI API calls only for missing sessions. Return enough creation state to apply final focus after any review tab is launched.
**Tech Stack:** Existing Rust workspace, serde/serde_json, recorded Runner calls and tempfile fixtures; no new dependency required.
**Spec:** factory:octonato/jam-factory/embedded-terminal/session-20261211-1941-ef89e25/spec.md

## Global Constraints
- `rexTemplate` references shared JSON files by absolute path, ordinary paths relative to `~/Sources`, or home-expanded `~/...`.
- Preserve current session labels, no-template creation, and existing-session reuse.
- Every template terminal starts at the selected worktree root and receives its exact command argv.
- Final template focus applies only to newly created templated sessions and may target a floating pane; it follows review-tab startup as well.
- Use the installed Rex CLI through Runner; no live Rex tests, user-config changes, background processes, dependency additions, pushes or PRs.
- Session/plan/task files stay in the factory; add domain terms to GLOSSARY.md with the implementation.

## Review Focus
- Shared template paths and spaces: Task 1 tests two repo entries resolving to the same file, including absolute, home-expanded and Sources-relative paths.
- Invalid config/template data: Task 1 tests wrong types/blank paths and malformed ids, nodes, commands, focus, bounds, ratios and unknown fields.
- Broken templates when reopening: Task 2 tests reuse without loading a missing or invalid template.
- Floating target id and late review focus: Task 2 records Rex call ordering and returned ids for both cases.
- Partial failures: Task 2 tests later-layer/focus failures preserve the created session and never destroy/retry it.

---

### Task 1: Resolve shared template paths and validate template layouts

**Files:**
- Modify: `app/store/src/root.rs`
- Create: `app/tui/src/rex_template.rs`
- Modify: `app/tui/src/lib.rs`
- Modify: `GLOSSARY.md`
- Update any existing RepoEntry test literals affected by the new optional field.

**Interfaces:**
- Add `pub rex_template: Option<PathBuf>` to `jam_factory_store::root::RepoEntry`. Existing `resolve_repo_entries(home: &Path) -> Result<Vec<RepoEntry>, ReposError>` resolves it from optional `rexTemplate`. No file content is read by config resolution.
- Add module `jam_board_tui::rex_template` with `pub struct Template` and `pub struct Floating`; internal fields stay private to preserve validation.
- `Template::read(path: &Path) -> Result<Template, String>` reads/validates the full file and names its path in errors.
- `Template::layout(&self, worktree: &str) -> serde_json::Value` returns the base Rex layout.
- `Template::pane_ids(&self) -> Vec<&str>` gives base-layout block ids in Rex before/after traversal order.
- `Template::floating(&self) -> &[Floating]` and `Template::focus(&self) -> &str`.
- `Floating::layout(&self, worktree: &str) -> serde_json::Value`, `Floating::pane_ids(&self) -> Vec<&str>`, `Floating::bounds(&self) -> [f64; 4]`.
- Layout output uses Rex `block`/`split` nodes, `com.superlogical.terminal.shell`, id as label, supplied cwd and optional exact command. Omitted split ratios become 0.5.

- [ ] Write and run failing tests for config path resolution, absent setting, blank/non-string settings and shared references across two repo keys. Keep other config defaults unchanged.
- [ ] Parse/resolve the new optional field using current root.rs conventions and update affected literals.
- [ ] Write and run failing parser/output tests: nested horizontal/vertical splits, a floating layout, all cwd/argv preserved (including spaces/empty non-executable arguments), missing command opening a shell, and traversal order matching generated trees.
- [ ] Implement the spec's JSON contract and full validation before exposing a Template. Reject unknown fields and nodes with both/neither block/split; duplicate/blank/too-long ids; missing/nonexistent focus; empty commands/empty executable; bad bounds/ratios.
- [ ] Check unreadable and malformed files produce path-bearing errors; include unknown fields nested under a block/split/float and ids duplicated across base/floats.
- [ ] Add a concise `Rex template` glossary definition explaining a shared file, layout/commands and initial focus.
- [ ] Run `cargo test --locked -p jam-factory-store -p jam-board-tui`, `cargo build --locked -p jam-factory-store -p jam-board-tui`, and `cargo fmt --all -- --check` from app/. Fix failures. Never commit; return READY only after gates pass.

### Task 2: Apply templates during session creation and focus the selected pane

**Files:**
- Modify: `app/tui/src/rex.rs`
- Modify: `app/tui/src/actions.rs`
- Modify: `README.md`
- Use Task 1's existing config and rex_template APIs; extend their tests only if a real integration gap requires it.

**Interfaces:**
- Consume `RepoEntry.rex_template` and the complete `Template`/`Floating` interface from Task 1.
- Keep `rex::session_labels`, `rex::label` and `rex::in_repo` behavior unchanged.
- Extend the session-opening context to include the configured main checkout. Choose a compact context struct or explicit parameter without exceeding clippy argument-count limits.
- Factor home/config access so unit tests can pass temporary homes. Production may use `std::env::home_dir`; tests must not mutate HOME or inspect the real user's config.
- Only a failed existing-session lookup leads to config/template resolution. Match the main checkout against `resolve_repo_entries(home)` and select that entry's already-resolved template path.
- Track whether creation used a template and the final Rex block id, so review-tab startup precedes final focus only for newly created templated sessions.

- [ ] Add and run failing recorded-Runner tests for creation from a multi-pane template, including both tiled and floating focus targets. Assert exact generated argv/cwd, split ratios, floating bounds, target window, before/after returned block-id mapping, and that focus is the last layout action before app selection.
- [ ] Extend session.create response parsing to retain initial window and block ids; keep no-template responses compatible with existing numeric/string ids.
- [ ] Load/validate template content and worktree directory before creation, then create the tiled window and floating layers in file order. Use session-scoped CLI invocations (e.g. `rex api call -s SESSION METHOD ARGS`) so each CLI process attaches correctly; a standalone session.attach in a previous process does not persist.
- [ ] Set final `session.focus_block` to the chosen returned block id after all setup and after any review helper's extra tab. Finish with existing Rex.app selection.
- [ ] Pass the main checkout through Enter, new-worktree, PR checkout and review flows in actions.rs. Repositories without configuration retain the current one-shell behavior.
- [ ] Add reuse tests where template files are missing/malformed, asserting no new layout/focus calls and no file loading. Include a recorded new-session review test proving the review command still starts and final template focus follows it; existing-session review behavior stays unchanged.
- [ ] Add preflight-failure tests asserting no session.create for invalid/unreadable templates and nonexistent worktree directories.
- [ ] Add layer, id-count/reply and focus failure tests. Stop on failure, include the surviving session id and failed step, and assert no destroy/retry/app selection occurs. Preserve already-running programs.
- [ ] Document `rexTemplate` with two repo entries sharing one path, its three path forms, a complete template showing nested splits/a floating block/`focus`, commands as argv, default shell/worktree cwd, reuse and partial-failure behavior.
- [ ] Run `cargo test --locked -p jam-board-tui -p jam-factory-store`, `cargo build --locked -p jam-board-tui`, and `cargo fmt --all -- --check`. Then run the repository's full non-install gates: `just build` from app/. Fix failures. Never install, commit, push or open a PR; return READY with evidence.

## Self-review
The two tasks cover configuration, shared paths, parsing, full preflight validation, all four creation entry points, existing-session reuse, final tiled/floating/review focus, partial failures and user documentation. Task 1 exposes explicit validated interfaces so Task 2 does not invent a second template interpretation.
