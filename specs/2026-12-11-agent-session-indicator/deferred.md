# Deferred: session-20261211-2118-050fe27

### E1: Stale test name for the down-server cycle
- round: 1 (F3)
- location: app/tui/src/poll.rs:446
- issue: none

The test `a_down_server_sends_only_marks_rex_and_the_error` now also expects `Update::Agents(HashMap::new())` (poll.rs:455). The name no longer lists what the cycle sends, so a reader of a failure gets a wrong account of the test.

**Suggested fix:** Rename the test so it names the agents update too.

### E2: No test runs the agents Lua script
- round: 1 (Q1)
- location: app/tui/src/agents.lua
- issue: none

Every test stubs the `rex do` reply. A renamed field such as `creator_name` or `effective_app` gives an empty map: no marks, no error and no failing test.

**Suggested fix:** Run `app/tui/src/agents.lua` against a stubbed `rex.call` in a test.

### E3: Done ranks above Working
- round: 1 (Q2)
- location: app/tui/src/agents.rs:33
- issue: none

When one agent still works and another is done in the same worktree, the row shows a steady filled green circle, and nothing shows that work is still running.

**Suggested fix:** Decide whether `Working` should outrank `Done`, or whether a mixed worktree needs its own mark.

### E4: A stale error hides a live blocked agent
- round: 1 (Q3)
- location: app/tui/src/agents.rs:33
- issue: none

`Error` ranks above `Blocked`, and Rex keeps `done` and `error` records after the program exits. A Claude that crashed earlier keeps the row red, and the red hides another agent that waits for the user now. After the user quits an agent, the row also keeps a filled mark until a new report replaces the record.

**Suggested fix:** Decide whether `Blocked` should outrank `Error`, and whether records of exited agents should count.

### E5: Agent detection not checked against live Claude Code and Codex
- round: 1 (Q4)
- location: app/tui/src/agents.rs:52
- issue: none

`is_agent` does a case-sensitive `starts_with` on `effective_app`, then falls back to the owner process name. A record without `app` from a native Claude Code install may carry the version as its process name, and would not count.

**Suggested fix:** Check the records of a live Rex session running Claude Code and Codex, and adjust the match.

### E6: The poll may wake idle terminals
- round: 1 (Q5)
- location: app/tui/src/agents.lua
- issue: none

The 5 s poll calls `program_status` on every terminal of every labelled session. `rex api` labels `modes`, `ports` and `program_resume_records` "doesn't wake an idle terminal", but not `program_status`. Rex also emits a `terminal.program_status_changed` event.

**Suggested fix:** Confirm with Rex whether `program_status` wakes an idle terminal. If it does, follow the event instead of polling.
