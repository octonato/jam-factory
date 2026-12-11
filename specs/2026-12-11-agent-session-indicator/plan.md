# Agent mark Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Show the state of the Claude and Codex agents of each worktree's Rex session as an agent mark in the Jam Board Worktrees pane, and move the action mark right of the PR number.

**Architecture:** A new `agents` module in the TUI runs one `rex do` Lua script per poll. The script returns every program status record of every labelled Rex session. Rust filters the agent records and keeps the most urgent state per session label. The poll sends that map through the feed into the board's rows, and the UI draws it, with a blink phase computed in the run loop.

**Tech Stack:** Rust, ratatui, serde, the `rex` CLI (Lua via `rex do`).

**Spec:** `factory:octonato/jam-factory/agent-session-indicator/session-20261211-2118-050fe27/spec.md`

## Global Constraints

- All TUI code lives in `app/tui/src/`. Run builds and tests from `app/`.
- `rex` runs through the existing `Runner` trait (`app/tui/src/runner.rs`), never `std::process` directly.
- Every `rex` call from the poll passes `--autostart=false` (the `NO_AUTOSTART` constant in `rex.rs`).
- Priority, most urgent first: `error` > `blocked` > `done` > `working` > `idle`.
- Glyphs and colors: `error` filled `●` red; `blocked` filled `●` `ORANGE` (`Color::Rgb(255, 165, 0)`); `done` filled `●` green; `working` open `○` green, blinking; `idle` open `○` green; no agent record: one blank.
- Blink cycle 3 s: shown for the first 1.5 s, blank for the next 1.5 s.
- An agent record has an `app` or an `owner` that starts with `claude` or `codex`.
- An unknown `state` counts as `idle`.
- A failed or malformed `rex` reply gives no agent marks and never reaches the error line.
- Every new `.rs` file starts with the Apache license header the other files use.
- Comments follow `~/.claude/CLAUDE.md`: one sentence, states what the thing is or does.

## Review Focus

- A Rex server with no sessions returns `{"records": {}}` (an empty Lua table), not `[]`. It must parse as no records. Test in Task 1.
- A record with neither `app` nor `owner` (for example a shell script's status) must not count. Test in Task 1.
- A record with a `state` Rex adds later, such as `paused`, must count as `idle`, not drop the record. Test in Task 1.
- A hidden worktree row must gray its agent mark like every other cell. The existing `item_cells` loop does it; Task 3 adds a test.
- A row whose Rex session label has no agent record but has other records (a build reporting `working`) shows a blank. Test in Task 1 (filtering) and Task 2 (row gets `None`).

---

### Task 1: Read agent states from Rex

**Files:**
- Create: `app/tui/src/agents.rs`
- Create: `app/tui/src/agents.lua`
- Modify: `app/tui/src/lib.rs` (add `pub mod agents;`, next to `pub mod rex;`)
- Test: in `app/tui/src/agents.rs`, `#[cfg(test)] mod tests`

**Interfaces:**
- Produces:
  - `pub enum AgentState { Idle, Working, Done, Blocked, Error }`, deriving `Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord`, declared in that order so `Ord` follows the priority (`Error` is the greatest).
  - `pub fn agent_states(runner: &dyn Runner) -> Result<HashMap<String, AgentState>, String>`: the most urgent agent state per Rex session label. Labels without an agent record are absent.

- [ ] **Step 1: Write the failing tests**

Use a stub `Runner` that returns a fixed reply and records its calls, as `rex.rs` tests do. Tests:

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

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -p jam-board agents::` (use the TUI crate's package name from `app/tui/Cargo.toml`)
Expected: FAIL, the module does not exist.

- [ ] **Step 3: Write `agents.lua`**

Embed it with `const SCRIPT: &str = include_str!("agents.lua");`. Content (checked against a live Rex server):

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

- [ ] **Step 4: Implement `agent_states`**

Run `rex do --autostart=false -e SCRIPT --json` through `runner.run("rex", ...)`. Parse into a `serde_json::Value`; `records` is a JSON array, or an empty object for no records; anything else is an `Err`. Each record holds `label: String`, `state: String`, `app: Option<String>`, `owner: Option<String>`. A record counts when `app` or `owner` starts with `claude` or `codex`. Map `state` with `fn state(text: &str) -> AgentState` (`"working"`, `"done"`, `"blocked"`, `"error"`, anything else `Idle`). Keep the `max` per label.

- [ ] **Step 5: Run the tests to see them pass**

Run: `cargo test -p <tui package> agents::`
Expected: PASS.

- [ ] **Step 6: Run the whole check**

Run: `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test` from `app/`.
Expected: all clean.

---

### Task 2: Carry agent states to the rows

**Files:**
- Modify: `app/tui/src/feed.rs` (`Update`, `Feed`, `Feed::board`)
- Modify: `app/tui/src/board.rs` (`Row`, `build`, `row`)
- Modify: `app/tui/src/poll.rs:148 (148-150)` (send the new update)
- Modify: every test helper that builds a `Row` (`app.rs`, `board.rs`, `ui.rs` tests): add `agent: None`
- Test: `feed.rs`, `board.rs`, `poll.rs` test modules

**Interfaces:**
- Consumes: `agents::{AgentState, agent_states}` from Task 1.
- Produces:
  - `Update::Agents(HashMap<String, AgentState>)`.
  - `Row.agent: Option<AgentState>`: the agent state of the row's Rex session, `None` without an agent record.
  - `board::build(repos, prs, stats, github, marks, rex, agents: &HashMap<String, AgentState>, user)`: `agents` goes right after `rex`.

- [ ] **Step 1: Write the failing tests**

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

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -p <tui package>`
Expected: FAIL to compile, `agent` and `Update::Agents` do not exist.

- [ ] **Step 3: Implement**

- `Feed` stores `agents: HashMap<String, AgentState>`; `Update::Agents(agents) => self.agents = agents`.
- `board::row` sets `agent: agents.get(&label).copied()`, with the `label` it already builds for `rex`.
- `poll` sends `Update::Agents(agents::agent_states(runner).unwrap_or_default())` right after `Update::Rex`.
- The existing poll stub runner must answer the new `rex do` call; update its replies so the existing poll tests keep their meaning.

- [ ] **Step 4: Run the tests to see them pass**

Run: `cargo test -p <tui package>`
Expected: PASS.

- [ ] **Step 5: Run the whole check**

Run: `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test` from `app/`.
Expected: all clean.

---

### Task 3: Draw the agent mark and move the action mark

**Files:**
- Modify: `app/tui/src/ui.rs` (`draw`, `draw_pane`, `item_cells`, `row_cells`, `mark`, new `agent_mark`, `pr_cell`, `blink_on`)
- Modify: `app/tui/src/run.rs:154` (pass the blink phase)
- Modify: `GLOSSARY.md` (Jam Board section)
- Test: `ui.rs` test module

**Interfaces:**
- Consumes: `Row.agent` and `AgentState` from Tasks 1 and 2.
- Produces:
  - `pub const BLINK_CYCLE: Duration = Duration::from_secs(3);`
  - `pub fn blink_on(elapsed: Duration) -> bool`: `true` in the first half of each `BLINK_CYCLE`.
  - `pub fn draw(frame: &mut Frame, app: &App, blink: bool)`: `blink` is whether a `working` mark shows on this frame. `run.rs` passes `ui::blink_on(start.elapsed())`, with `start` an `Instant` taken before the loop.
  - `fn agent_mark(agent: Option<AgentState>, blink: bool) -> Span<'static>`.
  - `fn pr_cell(row: &Row) -> Line<'static>`: the PR number, then one space and the orange `●` when `row.marked`. The PRs modal keeps `number`.

- [ ] **Step 1: Write the failing tests**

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

- [ ] **Step 2: Run the tests to see them fail**

Run: `cargo test -p <tui package> ui::`
Expected: FAIL.

- [ ] **Step 3: Implement**

- `row_cells(row, blink)` puts `agent_mark(row.agent, blink)` in column 1 and `pr_cell(row)` in column 3. The `mark` function goes away; `pr_cell` reuses `ORANGE`.
- Thread `blink` from `draw` through `draw_pane` and `item_cells` to `row_cells`.
- Update the `ORANGE` comment: it is the color of the action mark and of a blocked agent mark.

- [ ] **Step 4: Update `GLOSSARY.md`**

- Add after **Rex mark**: `**Agent mark**: The circle on a row of Jam Board that shows the state of the Claude and Codex agents in its worktree's Rex session. An open green circle means idle, and a blinking one means working. A filled circle is green when done, orange when an agent waits for you and red on an error.`
- Change **Action mark** to start: `The orange dot right of the PR number on a row of Jam Board that needs action.`

- [ ] **Step 5: Run the tests to see them pass**

Run: `cargo test -p <tui package>`
Expected: PASS.

- [ ] **Step 6: Run the whole check**

Run: `cargo clippy --all-targets -- -D warnings`, `cargo fmt --check` and `cargo test` from `app/`.
Expected: all clean.
