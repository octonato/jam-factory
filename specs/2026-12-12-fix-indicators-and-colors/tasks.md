# Tasks: session-20261212-1157-47021d6

### T1: Hook script and hooks.json
- source: plan task 1
- status: done
- commit: .@d4bf32e

**Files:**
- Create: `claude-plugin/hooks/agent-state.sh`
- Create: `claude-plugin/hooks/hooks.json`
- Test: `app/tui/tests/agent_state_hook.rs`

**Interfaces:**
- Produces: the state file `{worktree}/.jam-factory/agents/{session_id}.json` holding `{"state":"<state>","started":"<UTC ISO-8601>","updated":"<UTC ISO-8601>"}`, read by T2. Times use `date -u +%Y-%m-%dT%H:%M:%SZ`.
- CLI: `agent-state.sh <idle|working|blocked|done|end>`, hook input JSON on stdin.

- [ ] **Step 1: Write the failing tests** in `app/tui/tests/agent_state_hook.rs`. Each test makes a temp dir, runs `git init` in a subfolder `my repo` (with a space), and runs `sh {CARGO_MANIFEST_DIR}/../../claude-plugin/hooks/agent-state.sh <arg>` with that folder as the working dir and `{"session_id":"abc-123","hook_event_name":"X"}` on stdin. A helper `fn run(dir: &Path, arg: &str, stdin: &str) -> Output`.
  - `each_state_writes_the_session_file`: for `idle`, `working`, `blocked`, `done`, the file `.jam-factory/agents/abc-123.json` parses as JSON with `state` equal to the arg, and `started` and `updated` match `^\d{4}-\d\d-\d\dT\d\d:\d\d:\d\dZ$`. The exit status is 0 and stdout is empty.
  - `started_survives_later_writes`: write `idle`, overwrite the file's `started` with `"2020-01-01T00:00:00Z"`, write `working`; `started` is still `2020-01-01T00:00:00Z`.
  - `end_deletes_the_file`: `idle` then `end`; the file is gone, the exit status is 0.
  - `the_folder_ignores_itself`: after `idle`, `.jam-factory/.gitignore` is `*\n`, and `git status --porcelain` prints nothing.
  - `a_subfolder_writes_at_the_worktree_root`: run from `my repo/src`; the file is at `my repo/.jam-factory/agents/abc-123.json`.
  - `a_write_leaves_no_temp_file`: after `working`, `.jam-factory/agents/` holds only `abc-123.json`.
  - `a_bad_session_id_writes_nothing`: stdin `{"session_id":"../x"}` and stdin `{}`; no `.jam-factory` folder exists, the exit status is 0.
  - `outside_git_does_nothing`: run in a plain temp dir; no `.jam-factory` folder exists, the exit status is 0.

- [ ] **Step 2: Run the tests to verify they fail.** Run `cargo test -p jam-board --test agent_state_hook` in `app/`. Expected: FAIL, the script does not exist.

- [ ] **Step 3: Write `claude-plugin/hooks/agent-state.sh`.** POSIX `sh`, no `set -e`. Steps: read stdin; take `session_id` with `sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p'`; exit 0 unless it matches `^[A-Za-z0-9-]+$`; `root=$(git rev-parse --show-toplevel 2>/dev/null) || exit 0`; on `end`, `rm -f` the file and exit 0; create `.jam-factory/agents`; write `.jam-factory/.gitignore` with the single line `*` when missing; read `started` from the existing file with `sed`, else use now; write to `{file}.tmp.$$`, then `mv` over the file. Send stderr of every command to `/dev/null`. End with `exit 0`. The script always exits 0 and prints nothing.

- [ ] **Step 4: Write `claude-plugin/hooks/hooks.json`.** Each entry runs `sh "${CLAUDE_PLUGIN_ROOT}/hooks/agent-state.sh" <arg>`:

| Event | Matcher | Arg |
|---|---|---|
| `SessionStart` | none | `idle` |
| `UserPromptSubmit` | none | `working` |
| `PreToolUse` | `AskUserQuestion` | `blocked` |
| `Notification` | `permission_prompt\|elicitation_dialog` | `blocked` |
| `PostToolUse` | none | `working` |
| `Stop` | none | `done` |
| `SessionEnd` | none | `end` |

- [ ] **Step 5: Run the tests to verify they pass.** Run `cargo test -p jam-board --test agent_state_hook` in `app/`. Expected: PASS. Also run `jq . claude-plugin/hooks/hooks.json` and expect valid JSON.

- [ ] **Step 6: Run `just check` and `just test` in `app/`.**

### T2: Read the state files in the TUI
- source: plan task 2
- status: done
- commit: .@1e3540f

**Files:**
- Modify: `app/tui/src/agents.rs` (replace the Rex code and its tests)
- Modify: `app/tui/src/poll.rs:150-156` and its tests (`StubRunner` agent replies, call lists, `a_poll_sends_the_agent_states`)
- Modify: `app/tui/src/feed.rs:37-38,52,84,126` and `agents_update_reaches_the_board`
- Modify: `app/tui/src/board.rs:43,199,280,311` and `rows_carry_the_agent_state_of_their_rex_session`
- Modify: `app/tui/src/ui.rs:369,463-471` only as far as it compiles; T3 draws the dots.
- Modify: `app/tui/src/rex.rs:470` back to private `fn call_with` if nothing else uses it.

**Interfaces:**
- Consumes: the state file `{worktree}/.jam-factory/agents/{session_id}.json` holding `{"state":"<idle|working|blocked|done>","started":"<UTC ISO-8601>","updated":"<UTC ISO-8601>"}`.
- Produces:
  - `pub enum AgentState { Idle, Working, Done, Blocked }` with `Debug, Clone, Copy, PartialEq, Eq`. No `Error`.
  - `pub fn agent_states(worktrees: &[String]) -> HashMap<String, Vec<AgentState>>`: keyed by worktree path; a worktree without sessions is absent; each list ordered by `started`, then file name; not truncated.
  - `Update::Agents(HashMap<String, Vec<AgentState>>)`.
  - `Row::agents: Vec<AgentState>`, replacing `Row::agent`, looked up by `worktree.path`.

- [ ] **Step 1: Write the failing tests** in `agents.rs`, each with a `tempfile::tempdir()` worktree and files written into `.jam-factory/agents/`:
  - `a_missing_folder_has_no_sessions`: the result has no entry for the worktree.
  - `sessions_are_ordered_by_started_then_by_name`: files `b.json` `working` `2026-12-12T10:00:00Z`, `a.json` `done` `2026-12-12T10:00:00Z`, `c.json` `blocked` `2026-12-12T09:00:00Z` give `[Blocked, Done, Working]`.
  - `bad_files_are_skipped`: `bad.json` holds `not json`, `odd.json` holds state `paused`, `ok.json` holds `idle`, and `notes.txt` holds `idle` JSON; the result is `[Idle]`.
  - `seven_sessions_are_all_returned`: seven files give seven states.
  - `each_worktree_gets_its_own_sessions`: two worktrees, one session each, keyed by their paths.

- [ ] **Step 2: Run the tests to verify they fail.** Run `cargo test -p jam-board agents::` in `app/`. Expected: FAIL to compile, `agent_states` has the old signature.

- [ ] **Step 3: Implement `agent_states`** in `agents.rs`. Deserialize each `*.json` into a private `struct StateFile { state: String, started: String }`. Compare `started` as strings, since all values share one UTC format. Remove `Session`, `Block`, `Record`, `Owner`, `list`, `agent_records`, `TERMINAL`, `AGENTS` and the Rex test stubs.

- [ ] **Step 4: Wire the poll, the feed and the board.** In `cache_cycle`, keep a clone of the linked worktree paths it already builds, or an empty list when repos fail, and send `Update::Agents(agents::agent_states(&worktrees))`. Update the poll tests: the Rex stub no longer answers `session.list_blocks` or `block.method`, and the call lists drop them. Rewrite `a_poll_sends_the_agent_states` with a temp worktree that holds one `working` file.

- [ ] **Step 5: Run all tests.** Run `just check` and `just test` in `app/`. Expected: PASS.

### T3: Dots, action mark, legend and glossary
- source: plan task 3
- status: done
- commit: .@154d5a9

**Files:**
- Modify: `app/tui/src/ui.rs` (`agent_mark` becomes `agent_dots`, `pr_cell`, `draw_pane` for the Worktrees pane border, the tests at 1329-1390 and 1360-1375)
- Modify: `GLOSSARY.md:115,119`

**Interfaces:**
- Consumes: `Row::agents: Vec<AgentState>` and `AgentState { Idle, Working, Done, Blocked }` from T2.
- Produces: `const MAX_DOTS: usize = 5;` and `fn agent_dots(agents: &[AgentState], blink: bool) -> Line<'static>` in `ui.rs`.

Dot glyphs: `Blocked` orange `●`, `Done` green `●`, `Working` green `○` when `blink`, else one space; `Idle` green `○`. Orange is the existing `ORANGE` constant `Color::Rgb(255, 165, 0)`. Green is `Color::Green`.

- [ ] **Step 1: Write the failing tests** in `ui.rs`:
  - `each_agent_state_has_its_dot`: for each state and both `blink` values, `agent_dots(&[state], blink)` gives the glyph and color above; `Working` with `blink == false` gives one space.
  - `dots_keep_their_order_and_stop_at_five`: `agent_dots(&[Done, Blocked, Idle, Working, Idle, Blocked, Done], true)` gives `●●○○○` with colors green, orange, green, green, green.
  - `a_blank_working_dot_keeps_its_place`: `agent_dots(&[Working, Blocked], false)` gives `" ●"`.
  - `the_agent_column_fits_the_widest_row`: a board with rows of 0, 1 and 3 sessions renders the branch column 2 cells right of where it is when every row has at most 1 session.
  - `the_action_mark_follows_the_pr_number`: the marked row shows `#42 ▲`, the `▲` in `ORANGE`.
  - `the_worktrees_pane_shows_the_legend`: the Worktrees pane's bottom border line contains `○ idle  ○ working (blinks)  ● done  ● blocked  ▲ PR activity`, with `● blocked` and `▲` in `ORANGE` and the other glyphs green.
  - Update `a_hidden_row_grays_its_agent_mark` to use `Blocked` and two sessions; every dot is dark gray.

- [ ] **Step 2: Run the tests to verify they fail.** Run `cargo test -p jam-board ui::` in `app/`. Expected: FAIL.

- [ ] **Step 3: Implement.** `agent_dots` takes the first `MAX_DOTS` states. The row cell uses it. The column width already fits the widest cell through `widths`; a row with no sessions gives an empty line, and the column stays at least 1 wide. `pr_cell` pushes `▲` instead of `●`. Put the legend on the Worktrees pane block with `title_bottom`. Remove the `error` match arm.

- [ ] **Step 4: Update `GLOSSARY.md`.** **Action mark**: the orange `▲` right of the PR number. **Agent mark**: one dot per Claude session in the worktree, from the agent state files; blocked is a filled orange circle, done a filled green circle, working a blinking open green circle, idle an open green circle. Add **Agent state file**: the file a Claude hook writes per Claude session in `{worktree}/.jam-factory/agents/`.

- [ ] **Step 5: Run all tests.** Run `just check` and `just test` in `app/`. Expected: PASS.

### T4: A nested `session_id` key writes a ghost state file
- source: round 1 F2
- status: done
- commit: .@ced529e

**Problem:** In `claude-plugin/hooks/agent-state.sh:13`, the greedy `.*"session_id"` in the `sed` takes the last `"session_id"` key in the hook input, not the first. When a tool input or response holds a `session_id` key, the hook writes `{that value}.json` instead of the file of the real session. `SessionEnd` removes only the real file, so the ghost file keeps a dot on the row for good. Repro: `{"session_id":"abc-123","cwd":"/x","hook_event_name":"PostToolUse","tool_name":"mcp__x","tool_input":{"session_id":"other-1"}}` fed to `agent-state.sh working` writes only `.jam-factory/agents/other-1.json`.

**Location:** `claude-plugin/hooks/agent-state.sh:13`; the test input `INPUT` in `app/tui/tests/agent_state_hook.rs:30` holds a single `session_id` key.

**Fix:** Take the first `"session_id"` match only, for example with `grep -o '"session_id"[[:space:]]*:[[:space:]]*"[^"]*"' | head -n 1`, then strip it to the value. Claude Code writes `session_id` first in the input. Keep the script POSIX `sh`. Add a test `a_nested_session_id_is_ignored` in `app/tui/tests/agent_state_hook.rs` with the repro input: it writes `abc-123.json` and no `other-1.json`.

### T5: Any `PostToolUse` turns `blocked` back into `working`
- source: round 1 F4
- status: done
- commit: .@ea52e7a

**Problem:** In `claude-plugin/hooks/hooks.json:45`, `PostToolUse` has no matcher and always writes `working`. `agent-state.sh` has no guard on the previous state. When parallel tools or parallel subagents run, one can stop at a permission prompt (`blocked`) while another finishes a tool. Its `PostToolUse` writes `working`, and the dot blinks green while Claude waits for the user.

**Location:** `claude-plugin/hooks/hooks.json:45`, `claude-plugin/hooks/agent-state.sh`.

**Fix:** Make `blocked` stick until the tool that raised it ends, or until the turn ends:
- On `PreToolUse` (every tool), the hook records the input's `tool_use_id` in the state file as `"tool":"<id>"` when the state is not `blocked`. It does not change the state. Add a `PreToolUse` entry with no matcher that runs `agent-state.sh tool`. Keep the `AskUserQuestion` entry: it writes `blocked` and records its own `tool_use_id` as `tool`.
- `blocked` from `Notification` keeps the recorded `tool`.
- `PostToolUse` writes `working` only when the state is not `blocked`, or when its `tool_use_id` equals the recorded `tool`. Otherwise it leaves the file as it is.
- `UserPromptSubmit`, `Stop` and `SessionStart` always write their state and clear `tool`.
- Take `tool_use_id` with the same first-match rule as `session_id`, and accept only `[A-Za-z0-9_-]`.
- The TUI reader ignores the extra `tool` field. Check that `app/tui/src/agents.rs` still parses a file that holds it.
- Tests in `app/tui/tests/agent_state_hook.rs`: `a_blocked_state_survives_another_tool` (tool `t1` recorded, `blocked`, `PostToolUse` of `t2` leaves `blocked`), `the_blocked_tool_clears_blocked` (`PostToolUse` of `t1` writes `working`), `stop_clears_blocked` (`blocked`, then `done` writes `done`), and `a_tool_does_not_change_the_state` (`working`, then `tool` keeps `working`).
