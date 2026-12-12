# Agent state from Claude Code hooks Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Claude Code hooks write one state file per Claude session in the worktree, and Jam Board shows one dot per session from these files instead of Rex program status records.

**Architecture:** A POSIX `sh` script in the Claude plugin writes `{worktree}/.jam-factory/agents/{session_id}.json` on each hook. The TUI poll reads these files for each linked worktree and sends the states keyed by worktree path. The Worktrees pane draws one dot per session, a `▲` action mark and a legend in the pane's bottom border.

**Tech Stack:** POSIX `sh`, Claude Code plugin hooks, Rust (ratatui 0.29, serde_json, tempfile for tests).

**Spec:** `factory:octonato/jam-factory/fix-indicators-and-colors/session-20261212-1157-47021d6/spec.md`

## Global Constraints

- State values: `idle`, `working`, `blocked`, `done`. No `error`.
- State file path: `{worktree}/.jam-factory/agents/{session_id}.json`, where `{worktree}` is `git rev-parse --show-toplevel` in the hook's working folder.
- State file content: `{"state":"<state>","started":"<UTC ISO-8601>","updated":"<UTC ISO-8601>"}`. Times use `date -u +%Y-%m-%dT%H:%M:%SZ`.
- `{worktree}/.jam-factory/.gitignore` holds the single line `*`.
- At most 5 dots per row. Order by `started`, then by file name. No gaps.
- Dot glyphs: `blocked` orange `●`, `done` green `●`, `working` green `○` blinking (blank phase is a space), `idle` green `○`. Orange is the existing `ORANGE` constant `Color::Rgb(255, 165, 0)`.
- Action mark: orange `▲`, one space right of the PR number: `#42 ▲`.
- Legend text: `○ idle  ○ working (blinks)  ● done  ● blocked  ▲ PR activity`, each glyph in its row color.
- The script always exits 0 and prints nothing.
- Comments follow `~/.claude/CLAUDE.md`: one sentence stating what the thing is or does.
- Run `just check` and `just test` in `app/` before each commit.

## Review Focus

- A worktree path with spaces: the script and the reader must handle `/Users/me/My Repos/x`. Task 1 adds a test with a space in the repo path.
- Two hooks writing the same file at once (`PostToolUse` and `Notification`): the atomic `mv` leaves a whole file, never a torn one. Task 1 checks that no temp file remains after a write.
- A hook run from a subfolder of the worktree: the file lands at the worktree root. Task 1 adds a test that runs the script from `src/`.
- A state file being written while the TUI reads it, or holding junk: the row skips that file and keeps the others. Task 2 covers a bad file next to a good one.
- A row whose session count drops from 3 to 2: the column shrinks and the dots shift left. Task 3 covers the width with rows of 0, 1 and 3 sessions.

---

### Task 1: Hook script and hooks.json

**Files:**
- Create: `claude-plugin/hooks/agent-state.sh`
- Create: `claude-plugin/hooks/hooks.json`
- Test: `app/tui/tests/agent_state_hook.rs`

**Interfaces:**
- Produces: the state file format in Global Constraints, read by Task 2.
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

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p jam-board --test agent_state_hook` in `app/`
Expected: FAIL, the script does not exist.

- [ ] **Step 3: Write `claude-plugin/hooks/agent-state.sh`**

POSIX `sh`, no `set -e`. Steps: read stdin; take `session_id` with `sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([^"]*\)".*/\1/p'`; exit 0 unless it matches `^[A-Za-z0-9-]+$`; `root=$(git rev-parse --show-toplevel 2>/dev/null) || exit 0`; on `end`, `rm -f` the file and exit 0; create `.jam-factory/agents`; write `.jam-factory/.gitignore` when missing; read `started` from the existing file with `sed`, else use now; write to `{file}.tmp.$$`, then `mv` over the file. Send stderr of every command to `/dev/null`. End with `exit 0`.

- [ ] **Step 4: Write `claude-plugin/hooks/hooks.json`**

Each entry runs `sh "${CLAUDE_PLUGIN_ROOT}/hooks/agent-state.sh" <arg>`:

| Event | Matcher | Arg |
|---|---|---|
| `SessionStart` | none | `idle` |
| `UserPromptSubmit` | none | `working` |
| `PreToolUse` | `AskUserQuestion` | `blocked` |
| `Notification` | `permission_prompt\|elicitation_dialog` | `blocked` |
| `PostToolUse` | none | `working` |
| `Stop` | none | `done` |
| `SessionEnd` | none | `end` |

- [ ] **Step 5: Run the tests to verify they pass**

Run: `cargo test -p jam-board --test agent_state_hook` in `app/`
Expected: PASS. Also run `jq . claude-plugin/hooks/hooks.json` and expect valid JSON.

- [ ] **Step 6: Commit**

### Task 2: Read the state files in the TUI

**Files:**
- Modify: `app/tui/src/agents.rs` (replace the Rex code and its tests)
- Modify: `app/tui/src/poll.rs:150-156` and its tests (`StubRunner` agent replies, call lists, `a_poll_sends_the_agent_states`)
- Modify: `app/tui/src/feed.rs:37-38,52,84,126` and `agents_update_reaches_the_board`
- Modify: `app/tui/src/board.rs:43,199,280,311` and `rows_carry_the_agent_state_of_their_rex_session`
- Modify: `app/tui/src/ui.rs:369,463-471` only as far as it compiles; Task 3 draws the dots.
- Modify: `app/tui/src/rex.rs:470` back to private `fn call_with` if nothing else uses it.

**Interfaces:**
- Consumes: the state file format of Task 1.
- Produces:
  - `pub enum AgentState { Idle, Working, Done, Blocked }` with `Debug, Clone, Copy, PartialEq, Eq`.
  - `pub fn agent_states(worktrees: &[String]) -> HashMap<String, Vec<AgentState>>`: keyed by worktree path; a worktree without sessions is absent; each list ordered by `started`, then file name; not truncated.
  - `Update::Agents(HashMap<String, Vec<AgentState>>)`.
  - `Row::agents: Vec<AgentState>`, replacing `Row::agent`, looked up by `worktree.path`.

- [ ] **Step 1: Write the failing tests** in `agents.rs`, each with a `tempfile::tempdir()` worktree and files written into `.jam-factory/agents/`:
  - `a_missing_folder_has_no_sessions`: the result has no entry for the worktree.
  - `sessions_are_ordered_by_started_then_by_name`: files `b.json` `working` `2026-12-12T10:00:00Z`, `a.json` `done` `2026-12-12T10:00:00Z`, `c.json` `blocked` `2026-12-12T09:00:00Z` give `[Blocked, Done, Working]`.
  - `bad_files_are_skipped`: `bad.json` holds `not json`, `odd.json` holds state `paused`, `ok.json` holds `idle`, and `notes.txt` holds `idle` JSON; the result is `[Idle]`.
  - `seven_sessions_are_all_returned`: seven files give seven states.
  - `each_worktree_gets_its_own_sessions`: two worktrees, one session each, keyed by their paths.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p jam-board agents::` in `app/`
Expected: FAIL to compile, `agent_states` has the old signature.

- [ ] **Step 3: Implement `agent_states`** in `agents.rs`. Deserialize each `*.json` into a private `struct StateFile { state: String, started: String }`. Compare `started` as strings, since all values share one UTC format. Remove `Session`, `Block`, `Record`, `Owner`, `list`, `agent_records`, `TERMINAL`, `AGENTS` and the Rex test stubs.

- [ ] **Step 4: Wire the poll, the feed and the board.** In `cache_cycle`, keep a clone of the linked worktree paths it already builds, or an empty list when repos fail, and send `Update::Agents(agents::agent_states(&worktrees))`. Update the poll tests: the Rex stub no longer answers `session.list_blocks` or `block.method`, and the call lists drop them. Rewrite `a_poll_sends_the_agent_states` with a temp worktree that holds one `working` file.

- [ ] **Step 5: Run all tests**

Run: `just check` and `just test` in `app/`
Expected: PASS.

- [ ] **Step 6: Commit**

### Task 3: Dots, action mark, legend and glossary

**Files:**
- Modify: `app/tui/src/ui.rs` (`agent_mark` becomes `agent_dots`, `pr_cell`, `draw_pane` for the Worktrees pane border, the tests at 1329-1390 and 1360-1375)
- Modify: `GLOSSARY.md:115,119`

**Interfaces:**
- Consumes: `Row::agents: Vec<AgentState>` from Task 2.
- Produces: `const MAX_DOTS: usize = 5;` and `fn agent_dots(agents: &[AgentState], blink: bool) -> Line<'static>` in `ui.rs`.

- [ ] **Step 1: Write the failing tests** in `ui.rs`:
  - `each_agent_state_has_its_dot`: for each state and both `blink` values, `agent_dots(&[state], blink)` gives the glyph and color in Global Constraints; `Working` with `blink == false` gives one space.
  - `dots_keep_their_order_and_stop_at_five`: `agent_dots(&[Done, Blocked, Idle, Working, Idle, Blocked, Done], true)` gives `●●○○○` with colors green, orange, green, green, green.
  - `a_blank_working_dot_keeps_its_place`: `agent_dots(&[Working, Blocked], false)` gives `" ●"`.
  - `the_agent_column_fits_the_widest_row`: a board with rows of 0, 1 and 3 sessions renders the branch column 2 cells right of where it is when every row has at most 1 session.
  - `the_action_mark_follows_the_pr_number`: the marked row shows `#42 ▲`, the `▲` in `ORANGE`.
  - `the_worktrees_pane_shows_the_legend`: the Worktrees pane's bottom border line contains `○ idle  ○ working (blinks)  ● done  ● blocked  ▲ PR activity`, with `● blocked` and `▲` in `ORANGE` and the other glyphs green.
  - Update `a_hidden_row_grays_its_agent_mark` to use `Blocked` and two sessions; every dot is dark gray.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p jam-board ui::` in `app/`
Expected: FAIL.

- [ ] **Step 3: Implement.** `agent_dots` takes the first `MAX_DOTS` states. The row cell uses it. The column width already fits the widest cell through `widths`; a row with no sessions gives an empty line, and the column stays at least 1 wide. `pr_cell` pushes `▲` instead of `●`. Put the legend on the Worktrees pane block with `title_bottom`. Remove the `error` match arm.

- [ ] **Step 4: Update `GLOSSARY.md`.** **Action mark**: the orange `▲` right of the PR number. **Agent mark**: one dot per Claude session in the worktree, from the agent state files; the glyphs and colors of Global Constraints. Add **Agent state file**: the file a Claude hook writes per Claude session in `{worktree}/.jam-factory/agents/`.

- [ ] **Step 5: Run all tests**

Run: `just check` and `just test` in `app/`
Expected: PASS.

- [ ] **Step 6: Commit**
