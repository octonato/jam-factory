## Review of aeadef3..084bfd2 (agent mark in Jam Board)

I reviewed the whole diff in one pass. I read the touched files at HEAD, checked the Rex API with `rex api describe`, and read the Rex Lua and Program Status docs.

**Checks**
- `cargo +1.95.0 test -p jam-board`: 245 tests pass (243 lib, 2 bin).
- `clippy --all-targets --locked -D warnings` and `fmt --check` are clean.
- I ran the real `agents.lua` against the local Rex server. It returns `{"records": {}}`, and the Rust side accepts that empty table.

### Strengths
- The design fits the existing code. `agent_states` follows the pattern of `rex::session_labels`: it runs with `NO_AUTOSTART`, uses `unwrap_or_default()` in the poll, and keys the result by the same label as the Rex mark (`board.rs:312`).
- One `rex do` script per poll replaces N×M separate CLI calls.
- `effective_app` is the right field, because it inherits `app` from parent records.
- Unknown states map to idle, as the Rex schema asks.
- Ordering the `AgentState` enum by urgency makes "most urgent wins" a single `max`.
- The empty Lua table (`{}`) case is handled and tested.
- The event loop redraws at least every 250 ms (`KEY_WAIT`), so the 3 s blink driven by `blink_on(start.elapsed())` really animates.
- The UI tests pin the real layout:
  - the agent mark sits between the Rex mark and the branch
  - `#212 ●` is orange
  - a hidden row grays its agent mark
- `GLOSSARY.md` defines **Agent mark** and updates **Action mark**, as `AGENTS.md` requires.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

**1. The `pcall` guards in `app/tui/src/agents.lua` do nothing. One failing session or terminal hides the agent mark of every worktree.**
- Where: `agents.lua:7`, `:10`, `:12` and `:19`.
- What's wrong: `rex.call` does not raise on failure. It returns `nil, err`. The Rex Lua reference says so ("Every call in this section returns a result table, or `nil` and an error message. A failure never raises an error"). So `pcall(rex.call, …)` returns `true, nil`. Then `blocks.blocks` (line 10) or `status.records` (line 19) indexes `nil` and aborts the whole script.
- Effect: `rex do` exits 1, `agent_states` returns `Err`, and `poll.rs:153` turns that into an empty map. Every row loses its mark for that poll.
- Evidence 1, a real call on this host:
  `pcall(rex.call, "session.list_blocks", {session_id = "session:0000…"})` gave `ok = true`, result `nil`, err `… session_id is required (status=400 code=bad_request)`.
- Evidence 2: I copied the script verbatim and stubbed `rex.call`. It has two labelled sessions. The terminal of `s1` returns `nil, "not_found"`, and `s2` has a blocked `claude-code` record. Running `rex do agents-sim.lua --json` gave:
  `Error: …:33: attempt to index a non-table object(nil) with key 'records'`
  So the blocked agent of `s2` is lost because of `s1`.
- When it happens:
  - The user closes a Rex tab or session while the script runs. This happens every 5 s. `block.method` then returns `not_found`, and every mark vanishes for one cycle.
  - Any terminal whose `program_status` call keeps failing would hide all marks for as long as it fails.
- Fix: test the return value, not `pcall`:
  `local blocks = rex.call("session.list_blocks", …)` then `if blocks then …`
  `local status = rex.call("block.method", …)` then `if status then …`
- Test gap: every test stubs the `rex do` reply, so nothing runs the script. That is how this slipped through.

#### Minor (Nice to Have)

**2. Stale test name:** `app/tui/src/poll.rs:446`, `a_down_server_sends_only_marks_rex_and_the_error`. The test now also expects `Update::Agents(HashMap::new())` (line 455), so "only marks, rex and the error" is no longer true.

### Questions (design, not findings)
- `AgentState` ranks `Done` above `Working` (`agents.rs:33`). Say one agent is still working and another is done in the same worktree. The row shows a steady filled green circle, and nothing shows that work is still running. Is that intended?

### Recommendations
- Add a way to exercise the Lua error paths, such as a stub `rex.call` prelude like the one above. Or move the per-call checks into Rust by keeping the script minimal.
- Side note for the caller: the `/tmp` tmpfs on this host is at 97% (about 240 MB free). My first build there failed with ENOSPC. I deleted that build directory, then built under the ignored `app/target/review-084bfd2` and removed it afterwards.

### Declined to judge
- **Stale records after the agent exits.** `done` and `error` survive a process exit, and `idle` may survive it. The mark can then stay after Claude quits. Rex owns record lifetime, and the spec says "as Rex reports it".
- **Owner-name fallback.** A native Claude install's process file name can be its version number, so the fallback may not match. It only matters when a record has no `app`, and there is no evidence Claude or Codex omit it.
- **PR column width.** The column grows or shrinks by 2 when any row gains or loses an action mark. Every column already sizes to its widest cell.
- **Glyph width.** `●` and `○` are ambiguous-width in CJK locales. The action and checkout marks already use `●`.
- **Shared labels.** Worktrees whose branches share a last segment share a label, so they share an agent state. This comes from the existing label scheme, and the Rex mark behaves the same.
- **A hung Rex server.** It can delay the poll by the `rex` 10 s timeout. The existing `session.list` call has the same exposure.
- **Jam Board Desktop and main-checkout lines** show no agent mark. The spec names only the terminal app's worktree rows.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The feature meets the spec, and it builds, lints and passes its tests. But the Lua script's error handling is dead code. One unreadable terminal or one closed session blanks the agent marks of every worktree, and no test covers the script.
