# Verify: aeadef3..084bfd2

- target: aeadef3..084bfd2
- repo: /Users/renato/Sources/octonato/jam-factory/agent-session-indicator
- branch: octonato/agent-session-indicator
- head: 084bfd2
- pr: none
- run: factory:octonato/jam-factory/agent-session-indicator/session-20261211-2118-050fe27/round-1/

## Reviewers

- jam:independent-reviewer: 671 changed lines
- superpowers:requesting-code-review: 671 changed lines

## Findings

### F1: The `pcall` guards in the agents script never catch a failed call
- severity: **should-fix**
- location: app/tui/src/agents.lua:7
- source: **superpowers:requesting-code-review**

`rex.call` does not raise on failure. It returns `nil` and an error message, so `pcall(rex.call, …)` returns `true, nil`. Line 10 (`blocks.blocks`) or line 19 (`status.records`) then indexes `nil` and aborts the whole script. `agent_states` returns `Err`, and app/tui/src/poll.rs:154 turns it into an empty map. One failing session or terminal hides the agent mark of every worktree for that poll.

**Evidence:** I ran `pcall(rex.call, "session.list_blocks", { session_id = "session:00000000" })` through `rex do --autostart=false --json` on this host. It returned `ok = true`, a `nil` result and a `bad_request` error. The same check on `block.method` with `method = "program_status"` also returned `ok = true` and a `nil` status. The reviewer ran a copy of the script with a stubbed `rex.call`. The terminal of session `s1` returned `nil, "not_found"`, and session `s2` had a blocked `claude-code` record. `rex do` failed with `attempt to index a non-table object(nil) with key 'records'`, so `s2` lost its orange mark. This happens when the user closes a Rex session or tab while the 5 s poll runs. It lasts as long as any one terminal's `program_status` call keeps failing.

**Suggested fix:** Test the first return value of `rex.call`, not the `pcall` status. Write `local blocks = rex.call("session.list_blocks", …)` then `if blocks then`, and do the same for `status` at line 12. See Q1 for the missing test of the script.

### F2: No test pins the order of Idle, Working and Done
- severity: **should-fix**
- location: app/tui/src/agents.rs:33
- source: **jam:independent-reviewer**

The `AgentState` order (agents.rs:33-39) decides which state a worktree shows, through the `max` at agents.rs:75. The tests pin only Blocked over Idle and Done (agents.rs:184), and Error over Blocked (agents.rs:202). Nothing compares two of Idle, Working and Done, so a reorder among them passes every test.

**Evidence:** The reviewer changed the enum to `Done, Working, Idle, Blocked, Error` in a throwaway worktree. `cargo test -p jam-board --lib` still passed all 243 tests. With that order, one Claude `done` and one Codex `idle` show the open idle circle, not the filled green circle. One `working` agent and one `idle` agent show a steady circle, not a blinking one. I checked the code: the `max` at agents.rs:75 is the only use of the order, and no test record set mixes two of these three states.

**Suggested fix:** Add cases to `the_most_urgent_agent_state_wins_per_label`: idle plus working gives `Working`, and working plus done gives `Done`.

### F3: Stale test name for the down-server cycle
- severity: **nit**
- location: app/tui/src/poll.rs:446
- source: **superpowers:requesting-code-review**

The test `a_down_server_sends_only_marks_rex_and_the_error` now also expects `Update::Agents(HashMap::new())` (poll.rs:455). The name no longer lists what the cycle sends, so a reader of a failure gets a wrong account of the test.

**Suggested fix:** Rename the test so it names the agents update too.

## Dropped

## Open questions

- Q1 (F1): Should a test run app/tui/src/agents.lua against a stubbed `rex.call`? Every test stubs the `rex do` reply. A renamed field such as `creator_name` or `effective_app` gives an empty map: no marks, no error and no failing test.
- Q2 (F2): `Done` ranks above `Working`. When one agent still works and another is done in the same worktree, the row shows a steady filled green circle, and nothing shows that work is still running. Is that intended?
- Q3 (F2): `Error` ranks above `Blocked`, and Rex keeps `done` and `error` records after the program exits. A Claude that crashed earlier keeps the row red, and the red hides another agent that waits for the user now. After the user quits an agent, the row also keeps a filled mark until a new report replaces the record. Are this ranking and this record lifetime intended?
- Q4: `is_agent` (agents.rs:52) does a case-sensitive `starts_with` on `effective_app`, then falls back to the owner process name. A record without `app` from a native Claude Code install may carry the version as its process name, and would not count. Was the detection checked against a live Rex session that runs Claude Code and Codex?
- Q5: The 5 s poll calls `program_status` on every terminal of every labelled session. `rex api` labels `modes`, `ports` and `program_resume_records` "doesn't wake an idle terminal", but not `program_status`. Does the poll wake idle terminals? Rex also emits a `terminal.program_status_changed` event.
