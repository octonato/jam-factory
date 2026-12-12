# Spec: agent state from Claude Code hooks

## Problem

The agent mark in the Jam Board Worktrees pane reads Rex program status records, which programs set with the OSC 7501 escape. The mark shows only when the agent runs in the same Rex session as the board. I run the board in one Rex session and open a separate session per worktree, so the mark never shows.

## Change

Claude Code hooks write the state of each Claude session to a file in the worktree. The board reads these files and shows one dot per Claude session. Rex no longer feeds the agent mark.

The scope is Claude Code only. Other agents show no dot.

The agent state is the state of the Claude session, not of a jam session. A jam session runs inside one agent turn, so it shows `working` or `blocked` while it runs and `done` when it ends.

### States

| State | Meaning |
|---|---|
| `idle` | The Claude session started and has no prompt yet. |
| `working` | The agent works on a prompt. |
| `blocked` | The agent waits for my answer or my permission. |
| `done` | The agent finished its turn and waits for my next prompt. |

### State files

- Each Claude session has one file: `{worktree}/.jam-factory/agents/{session_id}.json`.
- `{worktree}` is the output of `git rev-parse --show-toplevel` in the hook's working folder.
- The file holds:

  ```json
  {"state":"working","started":"2026-12-12T12:01:00Z","updated":"2026-12-12T12:03:10Z"}
  ```

- `started` is the UTC time of the session's first write. Later writes keep it.
- `updated` is the UTC time of the last write.
- `{worktree}/.jam-factory/.gitignore` holds the single line `*`, so git ignores the folder.

### Hooks

The Claude plugin ships `claude-plugin/hooks/hooks.json` and `claude-plugin/hooks/agent-state.sh`. Each hook runs the script through `${CLAUDE_PLUGIN_ROOT}`, with one argument:

| Hook (matcher) | Argument | Effect |
|---|---|---|
| `SessionStart` | `idle` | writes `idle` |
| `UserPromptSubmit` | `working` | writes `working` |
| `PreToolUse` (`AskUserQuestion`) | `blocked` | writes `blocked` |
| `Notification` (`permission_prompt`, `elicitation_dialog`) | `blocked` | writes `blocked` |
| `PostToolUse` | `working` | writes `working` |
| `Stop` | `done` | writes `done` |
| `SessionEnd` | `end` | deletes the file |

- `Notification` does not match `idle_prompt`.
- `PostToolUse` sets `working` after I answer a permission prompt or a question.

### The script

- Plain POSIX `sh`. It needs `git`, `sed`, `date` and `mv`, and no `jq` or `python3`.
- Reads the hook input JSON from stdin and takes `session_id` from it with `sed`. If `session_id` is missing, or is not made of letters, digits and `-`, it does nothing.
- Outside a git repo, it does nothing.
- Creates `.jam-factory/agents/` and `.jam-factory/.gitignore` when missing.
- Reads `started` from the existing file. If the file is missing or has no `started`, it uses the current time.
- Writes the file through a temp file in the same folder, then `mv`.
- With `end`, it deletes the file.
- Always exits 0 and prints nothing.

### Board (TUI)

- On each poll, the TUI reads `{worktree}/.jam-factory/agents/*.json` for each linked worktree it lists. It reads the files directly, without the server or Rex.
- A missing folder means no sessions. A file that does not parse, or has an unknown `state`, is skipped.
- A row's sessions are ordered by `started`, then by file name. When a session's file goes away, the dots after it move left. Dots never leave a gap.
- The agent cell shows one dot per session, at most 5. Sessions past the fifth are not shown.
- The agent column is as wide as the widest row's dots, at least 1.

| State | Dot |
|---|---|
| `blocked` | filled orange circle `●` |
| `done` | filled green circle `●` |
| `working` | open green circle `○`, blinking |
| `idle` | open green circle `○` |

- A `working` dot blinks with the current 3 s cycle. In its blank phase, it keeps its place as a space.
- A hidden row shows its dots in dark gray, as today.
- The `error` state goes away.
- The TUI no longer calls Rex for agent states. The Rex `program_status` code in `app/tui/src/agents.rs` goes away. The Rex mark `▶` does not change.

### Action mark

The action mark becomes an orange `▲`, right of the PR number, separated by one space: `#42 ▲`. Esc still dismisses it.

### Legend

The Worktrees pane shows a footer line with a legend:

`○ idle  ○ working (blinks)  ● done  ● blocked  ▲ PR activity`

Each glyph has the color it has in the rows.

### Glossary

- Update **Agent mark**: one dot per Claude session in the worktree, from the state files the Claude hooks write.
- Update **Action mark**: an orange `▲` right of the PR number.
- Add **Agent state file**: the file a Claude hook writes per Claude session in `{worktree}/.jam-factory/agents/`.

## How to check

- A test runs `agent-state.sh` in a temp git repo with sample hook input. It checks each argument's file content, that `started` survives later writes, that `end` deletes the file, that a bad `session_id` writes nothing and that the script does nothing outside a git repo.
- Unit tests of the TUI reader cover a missing folder, a bad file, an unknown state, the order by `started` and the limit of 5.
- Rendering tests check each dot's glyph and color, the blink, several dots with no gap, the column width, the `▲` right of the PR number and the legend.
- Manually: install the plugin and start Claude in two worktree sessions. Give one a prompt, let it ask for a permission, then let it finish. Its dot goes blinking, orange, then filled green. Quit Claude, and the dot goes away.

## Assumptions

- Claude Code passes `session_id` in the stdin JSON of every hook listed above.
- The hook's working folder is inside the worktree the session works in.
- A Claude session that dies without `SessionEnd` leaves its last state behind. This gap is accepted.
- The 5 s poll interval is fast enough.
- The Repos pane does not change.
