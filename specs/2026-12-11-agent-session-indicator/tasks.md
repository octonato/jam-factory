# Tasks: session-20261211-2118-050fe27

### T1: Read agent states from Rex
- source: plan task 1
- status: done
- commit: .@75585b7

**Global constraints** (from the plan, apply to every task):

- All TUI code lives in `app/tui/src/`. Run builds and tests from `app/`.
- `rex` runs through the existing `Runner` trait (`app/tui/src/runner.rs`), never `std::process` directly.
- Every `rex` call from the poll passes `--autostart=false` (the `NO_AUTOSTART` constant in `rex.rs`).
- Priority, most urgent first: `error` > `blocked` > `done` > `working` > `idle`.
- An agent record has an `app` or an `owner` that starts with `claude` or `codex`.
- An unknown `state` counts as `idle`.
- A failed or malformed `rex` reply gives no agent marks and never reaches the error line.
- Every new `.rs` file starts with the Apache license header the other files use.
- Comments follow `~/.claude/CLAUDE.md`: one sentence, states what the thing is or does.

**Files:**
- Create: `app/tui/src/agents.rs`
- Create: `app/tui/src/agents.lua`
- Modify: `app/tui/src/lib.rs` (add `pub mod agents;`, next to `pub mod rex;`)
- Test: in `app/tui/src/agents.rs`, `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `pub enum AgentState { Idle, Working, Done, Blocked, Error }`, deriving `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord`, declared in that order so `Ord` follows the priority (`Error` is the greatest).
  - `pub fn agent_states(runner: &dyn Runner) -> Result<HashMap<String, AgentState>, String>`: the most urgent agent state per Rex session label. Labels without an agent record are absent.

**Step 1: Write the failing tests.** Use a stub `Runner` that returns a fixed reply and records its calls, as `rex.rs` tests do.

```rust
#[test]
fn the_script_runs_through_rex_do_without_autostart() {
    // calls == [["rex", "do", "--autostart=false", "-e", SCRIPT, "--json"]]
}

#[test]
fn the_most_urgent_agent_state_wins_per_label() {
    // records: a@o/r/x idle claude-code, a@o/r/x blocked codex (owner "codex"), a@o/r/x done claude
    //          a@o/r/y working (app "claude-code")
    // => {"a@o/r/x": Blocked, "a@o/r/y": Working}
}

#[test]
fn error_outranks_blocked() {
    // records: error and blocked on one label => Error
}

#[test]
fn only_claude_and_codex_records_count() {
    // app "cargo" working, owner "make" blocked, no app and no owner done => empty map
    // owner "claude" (no app) idle => counts
}

#[test]
fn an_unknown_state_is_idle() {
    // state "paused", app "claude-code" => Idle
}

#[test]
fn an_empty_lua_table_is_no_records() {
    // reply {"records": {}} => Ok(empty map)
}

#[test]
fn a_failed_or_malformed_reply_is_an_error() {
    // runner Err("rex not found") => Err; reply "not json" => Err; reply {"records": 3} => Err
}
```

**Step 2:** Run the TUI crate's tests (package name from `app/tui/Cargo.toml`) filtered to `agents::`. Expected: FAIL, the module does not exist.

**Step 3: Write `agents.lua`.** Embed it with `const SCRIPT: &str = include_str!("agents.lua");`. Content (checked against a live Rex server; an empty table comes back as `{"records": {}}`):

```lua
local TERMINAL = "com.superlogical.terminal"

local records = {}

for _, session in ipairs(rex.call("session.list").sessions or {}) do
  if session.label ~= nil and session.label ~= "" then
    local listed, blocks = pcall(rex.call, "session.list_blocks", { session_id = session.session_id })

    if listed then
      for _, block in ipairs(blocks.blocks or {}) do
        if block.creator_name == TERMINAL and block.block_id ~= nil then
          local ok, status = pcall(rex.call, "block.method", {
            session_id = session.session_id,
            block_id = block.block_id,
            method = "program_status",
          })

          if ok then
            for _, record in ipairs(status.records or {}) do
              table.insert(records, {
                label = session.label,
                state = record.state,
                app = record.effective_app,
                owner = record.owner and record.owner.name,
              })
            end
          end
        end
      end
    end
  end
end

return { records = records }
```

**Step 4: Implement `agent_states`.** Run `rex do --autostart=false -e SCRIPT --json` through `runner.run("rex", ...)`. Parse into a `serde_json::Value`; `records` is a JSON array, or an empty object for no records; anything else is an `Err`. Each record holds `label: String`, `state: String`, `app: Option<String>`, `owner: Option<String>`. A record counts when `app` or `owner` starts with `claude` or `codex`. Map `state` with `fn state(text: &str) -> AgentState` (`"working"`, `"done"`, `"blocked"`, `"error"`, anything else `Idle`). Keep the `max` per label.

**Step 5:** Run the `agents::` tests. Expected: PASS.

**Step 6:** Run `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test` from `app/`. Expected: all clean.

### T2: Carry agent states to the rows
- source: plan task 2
- status: done
- commit: .@69367c5

**Global constraints:** the same as T1.

**Files:**
- Modify: `app/tui/src/feed.rs` (`Update`, `Feed`, `Feed::board`)
- Modify: `app/tui/src/board.rs` (`Row`, `build`, `row`)
- Modify: `app/tui/src/poll.rs:148 (148-150)` (send the new update)
- Modify: every test helper that builds a `Row` (`app.rs`, `board.rs`, `ui.rs` tests): add `agent: None`
- Test: `feed.rs`, `board.rs`, `poll.rs` test modules

**Interfaces:**
- Consumes: `agents::{AgentState, agent_states}` from T1.
- Produces:
  - `Update::Agents(HashMap<String, AgentState>)`.
  - `Row.agent: Option<AgentState>`: the agent state of the row's Rex session, `None` without an agent record.
  - `board::build(repos, prs, stats, github, marks, rex, agents: &HashMap<String, AgentState>, user)`: `agents` goes right after `rex`.

**Step 1: Write the failing tests.**

```rust
// board.rs
#[test]
fn rows_carry_the_agent_state_of_their_rex_session() {
    // agents {"me@o/r/a": Done}; rows a and b => a.agent == Some(Done), b.agent == None
    // label "alice@o/r/f" for a row whose PR author is alice => uses the same label as the Rex mark
}

// feed.rs
#[test]
fn agents_update_reaches_the_board() {
    // apply Repos, then Agents({"me@o/r/a": Working}) => board().worktrees[0].agent == Some(Working)
    // apply Agents(empty) => agent == None
}

// poll.rs
#[test]
fn a_poll_sends_the_agent_states() {
    // stub runner answers the `rex do` call with one claude record => an Update::Agents with that label
    // stub runner fails the `rex do` call => Update::Agents(empty), and no error update mentions it
}
```

**Step 2:** Run the TUI crate's tests. Expected: FAIL to compile, `agent` and `Update::Agents` do not exist.

**Step 3: Implement.**

- `Feed` stores `agents: HashMap<String, AgentState>`; `Update::Agents(agents) => self.agents = agents`.
- `board::row` sets `agent: agents.get(&label).copied()`, with the `label` it already builds for `rex`.
- `poll` sends `Update::Agents(agents::agent_states(runner).unwrap_or_default())` right after `Update::Rex`.
- The existing poll stub runner must answer the new `rex do` call; update its replies so the existing poll tests keep their meaning.

**Step 4:** Run the TUI crate's tests. Expected: PASS.

**Step 5:** Run `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test` from `app/`. Expected: all clean.

### T3: Draw the agent mark and move the action mark
- source: plan task 3
- status: done
- commit: .@084bfd2

**Global constraints:** the same as T1, plus:

- Glyphs and colors: `error` filled `●` red; `blocked` filled `●` `ORANGE` (`Color::Rgb(255, 165, 0)`); `done` filled `●` green; `working` open `○` green, blinking; `idle` open `○` green; no agent record: one blank.
- Blink cycle 3 s: shown for the first 1.5 s, blank for the next 1.5 s.
- A hidden worktree row grays its agent mark like every other cell.

**Files:**
- Modify: `app/tui/src/ui.rs` (`draw`, `draw_pane`, `item_cells`, `row_cells`, `mark`, new `agent_mark`, `pr_cell`, `blink_on`)
- Modify: `app/tui/src/run.rs:154` (pass the blink phase)
- Modify: `GLOSSARY.md` (Jam Board section)
- Test: `ui.rs` test module

**Interfaces:**
- Consumes: `Row.agent` and `AgentState` from T1 and T2.
- Produces:
  - `pub const BLINK_CYCLE: Duration = Duration::from_secs(3);`
  - `pub fn blink_on(elapsed: Duration) -> bool`: `true` in the first half of each `BLINK_CYCLE`.
  - `pub fn draw(frame: &mut Frame, app: &App, blink: bool)`: `blink` is whether a `working` mark shows on this frame. `run.rs` passes `ui::blink_on(start.elapsed())`, with `start` an `Instant` taken before the loop.
  - `fn agent_mark(agent: Option<AgentState>, blink: bool) -> Span<'static>`.
  - `fn pr_cell(row: &Row) -> Line<'static>`: the PR number, then one space and the orange `●` when `row.marked`. The PRs modal keeps `number`.

**Step 1: Write the failing tests.**

```rust
#[test]
fn blink_on_shows_the_first_half_of_each_cycle() {
    // 0 ms, 1499 ms, 3000 ms => true; 1500 ms, 2999 ms, 4500 ms => false
}

#[test]
fn each_agent_state_has_its_mark() {
    // Error => "●" Red; Blocked => "●" ORANGE; Done => "●" Green;
    // Working (blink true) => "○" Green; Working (blink false) => " ";
    // Idle (blink false) => "○" Green; None => " "
}

#[test]
fn the_agent_mark_sits_between_the_rex_mark_and_the_branch() {
    // replaces rex_mark_comes_before_the_action_mark:
    // row jb-tui with rex and agent Done => column("▶") < column("●") < column("jb-tui")
}

#[test]
fn the_action_mark_follows_the_pr_number() {
    // marked row with PR 42 => the line contains "#42 ●", and "●" is right of "#42"
    // unmarked row with PR 42 => the line contains "#42" and no "●"
}

#[test]
fn a_hidden_row_grays_its_agent_mark() {
    // hidden row with agent Error => the "●" cell's fg is DarkGray
}
```

Update the existing tests that call `draw` or look for `●` (`ui.rs:1286 (1286-1308)` and the `buffer` helper) for the new signature and positions.

**Step 2:** Run the `ui::` tests. Expected: FAIL.

**Step 3: Implement.**

- `row_cells(row, blink)` puts `agent_mark(row.agent, blink)` in column 1 and `pr_cell(row)` in column 3. The `mark` function goes away; `pr_cell` reuses `ORANGE`.
- Thread `blink` from `draw` through `draw_pane` and `item_cells` to `row_cells`.
- Update the `ORANGE` comment: it is the color of the action mark and of a blocked agent mark.

**Step 4: Update `GLOSSARY.md`.**

- Add after **Rex mark**: `**Agent mark**: The circle on a row of Jam Board that shows the state of the Claude and Codex agents in its worktree's Rex session. An open green circle means idle, and a blinking one means working. A filled circle is green when done, orange when an agent waits for you and red on an error.`
- Change **Action mark** to start: `The orange dot right of the PR number on a row of Jam Board that needs action.`

**Step 5:** Run the TUI crate's tests. Expected: PASS.

**Step 6:** Run `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test` from `app/`. Expected: all clean.

### T4: The `pcall` guards in the agents script never catch a failed call
- source: round 1 F1
- status: done
- commit: .@fdc0a73

**Location:** `app/tui/src/agents.lua:7` (also lines 10, 12 and 19).

**Problem:** `rex.call` does not raise on failure. It returns `nil` and an error message, so `pcall(rex.call, …)` returns `true, nil`. Line 10 (`blocks.blocks`) or line 19 (`status.records`) then indexes `nil` and aborts the whole script. `agent_states` returns `Err`, and `app/tui/src/poll.rs:154` turns it into an empty map. One failing session or terminal hides the agent mark of every worktree for that poll. This happens when the user closes a Rex session or tab while the 5 s poll runs. A reviewer reproduced it: a copy of the script with a stubbed `rex.call`, where the terminal of session `s1` returned `nil, "not_found"` and session `s2` had a blocked `claude-code` record, failed with `attempt to index a non-table object(nil) with key 'records'`.

**Suggested fix:** Test the first return value of `rex.call`, not the `pcall` status. Write `local blocks = rex.call("session.list_blocks", …)` then `if blocks then`, and do the same for `status` from `block.method`. Drop `pcall`. Check the script by hand with `rex do --autostart=false <script> --json` on the local Rex server: it must still return `{"records": {}}` when there are no sessions.

The Rex Lua reference says: "Every call in this section returns a result table, or `nil` and an error message. A failure never raises an error."

Run builds and tests from `app/` with `cargo +1.95.0 … --manifest-path app/Cargo.toml`. The `jam-board-desktop` crate builds only on macOS; exclude it from clippy and the tests.

### T5: No test pins the order of Idle, Working and Done
- source: round 1 F2
- status: done
- commit: .@739f883

**Location:** `app/tui/src/agents.rs:33` (the `AgentState` enum, 33-39), and its tests.

**Problem:** The `AgentState` order decides which state a worktree shows, through the `max` in `agent_states` (agents.rs:75). The tests pin only Blocked over Idle and Done, and Error over Blocked. Nothing compares two of Idle, Working and Done, so a reorder among them passes every test. A reviewer changed the enum to `Done, Working, Idle, Blocked, Error` and all 243 tests still passed. With that order, one Claude `done` and one Codex `idle` show the open idle circle, not the filled green circle.

**Suggested fix:** Add cases to `the_most_urgent_agent_state_wins_per_label` (or a new test): idle plus working on one label gives `Working`, and working plus done on one label gives `Done`. The priority, most urgent first, is `error` > `blocked` > `done` > `working` > `idle`.

Run builds and tests from `app/` with `cargo +1.95.0 … --manifest-path app/Cargo.toml`. The `jam-board-desktop` crate builds only on macOS; exclude it from clippy and the tests.
