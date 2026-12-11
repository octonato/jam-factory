NEEDS WORK

## Findings

1. **should-fix**: `app/tui/src/agents.rs:33` (the `AgentState` order, 33-39) and the test `agents.rs:184`.
   The "most urgent state wins" rule is tested only at the top of the order. The order among `Idle`, `Working` and `Done` has no test, so a reorder goes unnoticed.
   Evidence: a mutation in a throwaway worktree changed the enum to `Done, Working, Idle, Blocked, Error`. `cargo test -p jam-board --lib` still passed all 243 tests. With that order, a worktree with one Claude `done` and one Codex `idle` shows the open idle circle, not the filled green circle. One `working` agent plus one `idle` agent shows a steady circle instead of a blinking one. The existing cases only cover idle+blocked+done → blocked and error vs blocked. Add label cases for idle+working → `Working` and working+done → `Done`.

## Questions

- **A stale `error` hides a live `blocked` agent.** Under the Rex program status protocol, `done` and `error` records outlive the program, but `blocked` and `working` records are dropped when it exits. With `Error > Blocked` (pinned by `error_outranks_blocked`, `agents.rs:202`), take a worktree where a Claude crashed earlier in one terminal. It stays red, and the red hides an agent in another terminal that is waiting for the user now. After the user quits an agent, the row also keeps a filled mark until a new report replaces the record. Is that the intended ranking and lifetime?
- **Agent detection by name.** `is_agent` (`agents.rs:52`) does a case-sensitive `starts_with` on `effective_app`, then falls back to the foreground process name. A record without `app` from a native Claude Code install may carry the version as its process name, and would not count. Was this checked against a live Rex session that runs Claude Code and Codex? I could not check it (see Verification).
- **No test runs `app/tui/src/agents.lua`.** If a field name such as `creator_name` or `effective_app` is renamed, the result is an empty map: no marks, no error and no failing test. The `rex.rs` sibling code is also tested only through stubs, so this is not a finding. I checked the script by hand (see Verification).
- **The 5 s poll calls `program_status` on every terminal.** `rex api` labels `modes`, `ports` and `program_resume_records` "doesn't wake an idle terminal". It does not say that for `program_status`. Does this poll wake idle terminals? Rex also emits a `terminal.program_status_changed` event.

## Verification

- Target: `aeadef3..084bfd2` on `octonato/agent-session-indicator`. Reviewed head `084bfd2acf780db67b8b9472c0594d1ac2778bd7`.
- I ran everything in a throwaway worktree at `084bfd2`. `/tmp` was full, so the build used the checkout's `app/target` as its target folder.
  - `cargo +1.95.0 test -p jam-board`: 243 + 2 passed.
  - `cargo fmt -p jam-board -- --check`: clean.
  - `cargo clippy -p jam-board --all-targets --locked -- -D warnings`: clean.
- Mutation: see finding 1. I reverted it and removed the worktree. The checkout is still clean.
- Local Rex server (Linux, no sessions):
  - Jam Board's exact call, `rex do --autostart=false -e <agents.lua> --json`, returns `{"records": {}}`. `records()` handles that empty-object case.
  - `rex api describe` confirms every field the script reads: `session.list`, `session.list_blocks` (`block_id`, `creator_name`), `block.method` (short `method` name) and `program_status` (`records[].state`, `effective_app`, `owner.name`).
  - A `block.method` call with the script's argument shape got `session_not_found`, so Rex accepted the arguments.
- I ran `agents.lua` through `rex do` with a fake `rex.call`. It skipped sessions with no label or an empty label, a failing `session.list_blocks`, `blocks: null`, non-terminal blocks and a failing `block.method`. A null `owner` decodes to `nil`. The output was as expected.
- The event loop redraws at least every 250 ms (`KEY_WAIT` in `app/tui/src/run.rs`), so the 1.5 s on / 1.5 s off blink shows.
- No finding on these:
  - Label matching reuses `rex::label`, as the Rex mark does.
  - If `rex do` fails, the map is empty and no poll error shows.
  - The changed tests are justified. The old action-mark position test was replaced, and the poll call-count asserts got stricter.
  - Every changed file belongs to the task.
  - `GLOSSARY.md` defines **Agent mark** and updates **Action mark**, as `AGENTS.md` requires.
- Not verified: a real Claude Code or Codex session reporting program status. I did not create a Rex session.
