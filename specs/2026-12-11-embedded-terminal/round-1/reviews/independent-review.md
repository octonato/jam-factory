READY TO PUSH

## Findings

None. I found no concrete correctness, regression, scope, documentation or test-integrity issue introduced by commits `e5ac4ba..0279ed2`.

The new-session path validates the complete template and absolute worktree directory before creating a session. Returned block ids are mapped in Rex's documented layout order, floating layers use explicit session attachment, and final focus follows any review-tab startup. Existing-session reuse precedes configuration/template access and sends no template layout or focus changes. The single-shell path retains its existing Rex calls. Configuration resolution, README documentation and the new glossary entry are consistent with the requested behavior and repository `AGENTS.md`.

## Questions

None.

## Verification

- Read both commit messages, the complete change and surrounding configuration, action, session, runner, repository-listing and board-polling code. Read repository `AGENTS.md`; no repository `CLAUDE.md` was found. Did not access `.nogit/` or other factory material.
- `cargo test -p jam-board-tui -p jam-factory-store`: passed, including 229 TUI library tests, 2 TUI binary tests and 135 store tests.
- `cargo fmt --all -- --check`: passed.
- `cargo clippy -p jam-board-tui -p jam-factory-store --all-targets --locked -- -D warnings`: passed.
- `git diff --check e5ac4ba..0279ed2`: passed; checkout remained clean at the reviewed head.
- Checked installed Rex API descriptions for `session.create`, `session.new_layer` and `session.focus_block`. Confirmed before/after block-id traversal order, floating focus support and the required reply fields. Read the live `block_creator.list` shell schema: array command arguments are preserved, login shells are the default, and `cwd` is the supported working-directory option.
- Assessed quiet-failure cases covered by the tests: missing/invalid templates and configuration during reuse, nested unknown fields, duplicate block ids across tiled/floating layouts, malformed commands and geometry, missing/nonabsolute/nondirectory worktrees, malformed creation/layer replies, duplicate/blank returned ids, and later-layer/final-focus errors. The recorded-runner tests assert stop-on-failure behavior without destroying or selecting the partial session.
- No live Rex session was created or GUI focus changed during this read-only review. Runtime conclusions rely on the recorded-call tests and the installed/live API contracts. The first live capability command was sandbox-blocked and its approval was aborted; the subsequent approved `rex api call block_creator.list` read succeeded.
