# Deferred: session-20261212-1157-47021d6

### E1: A server outage clears every dot
- round: 1 (F6)
- location: app/tui/src/poll.rs:153
- issue: none

When `api.repos()` fails, `poll.rs:98` gives an empty worktree list. Line 153 then sends `Update::Agents` with an empty map. The feed keeps the last repo rows, but every dot disappears until the server returns.

**Suggested fix:** Skip the `Agents` update when the repos call fails, or reuse the last worktree list.

### E2: `a_poll_sends_the_agent_states` fails in a checkout under a temp folder
- round: 1 (F7)
- location: app/tui/src/poll.rs:654
- issue: none

`working_worktree()` creates its folder with `tempdir_in(CARGO_MANIFEST_DIR)`. In a checkout under `/tmp/`, `/private/tmp/` or `/var/folders/`, `Repo::without_temp_worktrees` drops that path, and the test fails.

**Suggested fix:** Build the worktree folder at a location that does not depend on where the checkout lives and that the temp filter never matches.

### E3: `SessionStart` also fires on compaction and resets the state to `idle`
- round: 1 (F8)
- location: claude-plugin/hooks/hooks.json:3
- issue: none

The `SessionStart` entry has no matcher, so it also runs with source `compact`. A compaction in the middle of a turn writes `idle`. A manual `/compact` turns `done` into `idle`.

**Suggested fix:** Add the matcher `startup|resume|clear`.

### E4: A FIFO or symlink in `.jam-factory/agents/` can freeze the board
- round: 1 (Q1)
- location: app/tui/src/agents.rs:77
- issue: none

The state reader opens every `*.json` with `fs::read_to_string`. A FIFO named `x.json` blocks the poll thread. A symlink to `/dev/zero` grows the read without bound. `note_url` in app/core/src/server/notes.rs:40 has the same weakness.

**Suggested fix:** Skip entries whose `symlink_metadata` is not a regular file, and cap the read size.

### E5: The hook writes nothing in a VM that mounts only the worktree
- round: 1 (Q2)
- location: claude-plugin/hooks/agent-state.sh:19
- issue: none

The `.git` file of a linked worktree points into the main checkout. If that path is missing, `git rev-parse` fails and the hook writes nothing. The README Lima setup mounts the whole source tree, so it works there.

**Suggested fix:** Walk up from the current folder to the first `.git` entry instead of calling git.

### E6: Esc leaves the dot at `working` or `blocked`
- round: 1 (Q3)
- location: claude-plugin/hooks/hooks.json:55
- issue: none

Claude Code does not run `Stop` after a user interrupt, so the last state stays until the next prompt.

**Suggested fix:** Map `Notification` with matcher `idle_prompt` to `done`, after checking that it fires after an interrupt and not while an `AskUserQuestion` is open.

### E7: The dot stays `blocked` while an approved tool runs
- round: 1 (Q4)
- location: claude-plugin/hooks/hooks.json
- issue: none

After the user approves a permission prompt, the dot stays `blocked` until the tool ends. For a build that can take minutes.

**Suggested fix:** Clear `blocked` when the permission is granted, if a hook event reports it.

### E8: The hook finds the worktree from its current folder
- round: 1 (Q5)
- location: claude-plugin/hooks/agent-state.sh:19
- issue: none

If a Claude session runs `cd` into a sibling worktree and the change persists, later hooks write there, and `SessionEnd` deletes the file only there.

**Suggested fix:** Resolve the worktree from the input's `cwd` or `$CLAUDE_PROJECT_DIR`.

### E9: The hook creates `.jam-factory/` in every git repo
- round: 1 (Q6)
- location: claude-plugin/hooks/agent-state.sh
- issue: none

The plugin runs in every Claude session, so the hook creates `.jam-factory/agents/` and `.jam-factory/.gitignore` in every git repo where Claude runs, also outside `config.json`. The folder stays after `SessionEnd`.

**Suggested fix:** Decide whether this is intended. If not, limit the hook to configured repos.

### E10: Plan approval may show as `working`
- round: 1 (Q7)
- location: claude-plugin/hooks/hooks.json
- issue: none

If `ExitPlanMode` approval raises no `permission_prompt` notification, a session waiting for plan approval shows as `working`.

**Suggested fix:** Check, and map `PreToolUse` with matcher `ExitPlanMode` to `blocked` if needed.

### E11: A failed tool after approval keeps `blocked`
- round: 1 (Q8)
- location: claude-plugin/hooks/hooks.json
- issue: none

`PostToolUse` fires only for tools that succeed. If Claude Code sends failed tools to `PostToolUseFailure`, an approved command that exits non-zero keeps `blocked` until the next successful tool.

**Suggested fix:** Map `PostToolUseFailure` to the same action as `PostToolUse`.
