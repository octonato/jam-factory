# Spec: agent mark in the Jam Board Worktrees pane

## Problem

The Worktrees pane of Jam Board shows whether a worktree has a Rex session (the Rex mark) and whether its PR has GitHub activity (the action mark). It does not show what the coding agents in that Rex session are doing. To find out whether Claude or Codex is working, done, waiting for me or failed, I have to open each session.

## Change

Add an **agent mark** to each worktree row. It shows the state of the Claude and Codex agents in the worktree's Rex session. Move the action mark next to the PR number.

### Source of the state

Rex keeps program status records per terminal. Programs set them with the OSC 7501 escape. The Rex method `com.superlogical.terminal.program_status` returns them. Each record has a `state`: `idle`, `working`, `done`, `blocked` or `error`. Claude Code and Codex already report their status this way.

- On every poll, the TUI runs one `rex do -e <script> --json` call, with the same `--autostart=false` flag `session.list` uses today.
- The Lua script walks every labelled Rex session, lists its terminal blocks and reads `program_status` from each one. It returns, per session label, the states of the agent records.
- A record is an agent record when its `effective_app` or its owner's process `name` starts with `claude` or `codex`. Other records are ignored.
- An unknown `state` is treated as `idle`, as the Rex API says.

### State of a worktree

The worktree's Rex session is the session whose label matches the row, as the Rex mark finds it today. The row's agent state is the most urgent state among that session's agent records:

| Priority | Rex state | Agent mark |
|---|---|---|
| 1 | `error` | filled red circle `●` |
| 2 | `blocked` | filled orange circle `●`, the action mark's orange |
| 3 | `done` | filled green circle `●` |
| 4 | `working` | open green circle `○`, blinking |
| 5 | `idle` | open green circle `○` |
| — | no agent record | blank |

`blocked` covers both "the agent asks for my attention" and "the agent is blocked".

### Blink

A `working` mark blinks with a 3 s cycle: it shows for 1.5 s, then is blank for 1.5 s. One constant holds the cycle length. The TUI already redraws every 250 ms, so the blink needs no new timer.

### Layout

- The agent mark takes the column the action mark uses today, right of the Rex mark.
- The action mark moves into the PR cell, right of the PR number, separated by one space: `#42 ●`. It keeps its orange color. A row without a PR shows no action mark, as today.
- Esc still dismisses the action mark.

### Failures

If the `rex` call fails or its reply does not parse, every row's agent mark is blank. The Rex mark, the action mark and the error line are unaffected. This matches how a missing Rex server is handled today.

### Glossary

- Add **Agent mark** to the Jam Board section of `GLOSSARY.md`.
- Update **Action mark** to say it sits right of the PR number.

## How to check

- Unit tests parse a stubbed `rex do` reply through the existing `Runner` stub. They cover agent filtering, the state priority and a failed or malformed reply.
- Rendering tests check each agent mark's glyph and color, the blink's shown and hidden phases, and the action mark right of the PR number.
- Manually: run `jam-board` with a Rex session per worktree. Start Claude in one, let it work, let it finish and let it ask for a permission. The mark goes blinking, filled green and orange in turn.

## Assumptions

- Claude Code reports an `effective_app` or a process name that starts with `claude`, and Codex one that starts with `codex`.
- The 5 s poll interval is fast enough for the agent mark.
- The Repos pane does not change.
