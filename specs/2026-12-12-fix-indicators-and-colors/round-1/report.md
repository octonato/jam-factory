# Verify: 03e448a..154d5a9

- target: 03e448a..154d5a9
- repo: /Users/renato/Sources/octonato/jam-factory/fix-indicators-and-colors
- branch: octonato/fix-indicators-and-colors
- head: 154d5a9
- pr: none
- run: factory:octonato/jam-factory/fix-indicators-and-colors/session-20261212-1157-47021d6/round-1/

## Reviewers

- jam:independent-reviewer: ran on the 1062 changed lines. It reviews the change without knowing how it was built.
- superpowers:requesting-code-review: ran on the same 1062 changed lines. It reviews the diff in one pass against the spec.

## Findings

### F2: A nested `session_id` key writes a ghost state file
- severity: **should-fix**
- location: claude-plugin/hooks/agent-state.sh:13
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The greedy `.*"session_id"` in the `sed` takes the last `"session_id"` key in the hook input, not the first. When a tool input or response holds a `session_id` key, the hook writes `{that value}.json` instead of the file of the real session. `SessionEnd` removes only the real file, so the ghost file keeps a dot on the row for good.

**Evidence:** I fed `{"session_id":"abc-123","cwd":"/x","hook_event_name":"PostToolUse","tool_name":"mcp__x","tool_input":{"session_id":"other-1"}}` to `agent-state.sh working` in a fresh git repo. The only file written was `.jam-factory/agents/other-1.json`. The real session got no update. The tests miss this: `INPUT` in app/tui/tests/agent_state_hook.rs:30 holds a single `session_id` key. A tool that takes a `session_id` argument triggers it, such as a Rex call.

**Suggested fix:** Take the first match only, for example with `grep -o '"session_id"[[:space:]]*:[[:space:]]*"[^"]*"' | head -n 1`. Claude Code writes `session_id` first in the input. Add a hook test with a nested `session_id` key.

### F4: Any `PostToolUse` turns `blocked` back into `working`
- severity: **should-fix**
- location: claude-plugin/hooks/hooks.json:45
- source: **superpowers:requesting-code-review, jam:independent-reviewer (question 2)**

`PostToolUse` has no matcher and always writes `working`. A tool that finishes while a permission prompt or question is open replaces `blocked`. The dot then blinks green while Claude waits for the user.

**Evidence:** In a fresh git repo, `agent-state.sh blocked` and then `agent-state.sh working` for the same session left `{"state":"working",...}`. The script has no guard on the previous state. The scenario is parallel tool calls or parallel subagents: one stops at a prompt, and the others keep finishing tools. The reviewers say subagent tool calls fire `PostToolUse` with the parent's `session_id`. I did not check that against Claude Code.

**Suggested fix:** Let `PostToolUse` replace `blocked` only for the tool that raised the prompt, which `PermissionRequest` identifies. Clear `blocked` on `UserPromptSubmit` and `Stop`. The author must decide the design.

### F6: A server outage clears every dot
- severity: **nit**
- location: app/tui/src/poll.rs:153
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

When `api.repos()` fails, `poll.rs:98` gives an empty worktree list. Line 153 then sends `Update::Agents` with an empty map. The feed keeps the last repo rows, but every dot disappears until the server returns. Before this change, the agent states came from Rex and did not depend on the server. The marks update in the same cycle sends nothing on failure and keeps the last value.

**Suggested fix:** Skip the `Agents` update when the repos call fails, or reuse the last worktree list.

### F7: `a_poll_sends_the_agent_states` fails in a checkout under a temp folder
- severity: **nit**
- location: app/tui/src/poll.rs:654
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

`working_worktree()` creates its folder with `tempdir_in(CARGO_MANIFEST_DIR)`. In a checkout under `/tmp/`, `/private/tmp/` or `/var/folders/`, `Repo::without_temp_worktrees` in app/tui/src/model.rs:43 drops that path, and the test fails. Both reviewers reproduced it in a worktree under `/tmp`: 254 tests passed and this one failed. No other test in app/ builds its folder this way.

**Suggested fix:** Build the worktree folder at a location that does not depend on where the checkout lives and that the temp filter never matches.

### F8: `SessionStart` also fires on compaction and resets the state to `idle`
- severity: **nit**
- location: claude-plugin/hooks/hooks.json:3
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The `SessionStart` entry has no matcher, so it also runs with source `compact`. A compaction in the middle of a turn writes `idle`, and the dot stops blinking until the next tool finishes. A manual `/compact` turns `done` into `idle`.

**Suggested fix:** Add the matcher `startup|resume|clear`.

## Dropped

- F1: A FIFO or symlink in `.jam-factory/agents/` can freeze the board: fails rule 3: `session` in app/tui/src/agents.rs:77 reads the file with `fs::read_to_string`. The sibling `note_url` in app/core/src/server/notes.rs:40 reads `.nogit/pr.md` and `.nogit/issue.md` of a worktree the same way, with no check for a regular file and no size limit. The code confirms the read has no guard. See Q1.
- F3: The hook writes nothing in a VM that mounts only the worktree folder: fails rule 4: the code confirms `git rev-parse --show-toplevel` at agent-state.sh:19 fails when the main checkout is not mounted. The README Lima setup mounts the whole source tree at the same path, and in that setup the hook works. I did not check the spec, so I cannot tell whether it requires the worktree-only case. See Q2.
- F5: An interrupted turn keeps its last state: fails rule 2: the code confirms `Stop` at hooks.json:55 is the only event that writes `done`. The reviewers say Claude Code does not run `Stop` after a user interrupt. The missing event belongs to the runtime. The only fix in this layer is a `Notification` mapping that the reviewers did not verify. See Q3.

## Open questions

- Q1 (F1): The README treats an agent in the VM as untrusted, and the agent can write `.jam-factory/agents/` in the worktree. Should the state reader skip entries that are not regular files and cap the read size? A FIFO named `x.json` blocks the poll thread. The independent reviewer reproduced the block in a probe test. The same read in `note_url` has the same weakness.
- Q2 (F3): Must the hook also work in a VM that mounts only the worktree folder? The `.git` file of a linked worktree points into the main checkout. If that path is missing, `git rev-parse` fails and the hook writes nothing. Walking up from the current folder to the first `.git` entry would avoid git.
- Q3 (F5): Do you accept that Esc leaves the dot at `working` or `blocked`? A `Notification` hook that maps `idle_prompt` to `done` would correct it after about 60 s. Does Claude Code send `idle_prompt` after an interrupt, and not while an `AskUserQuestion` is open?
- Q4: After the user approves a permission prompt, the dot stays `blocked` until the tool ends. For a build that can take minutes. Do you accept this?
- Q5: The hook finds the worktree from its current folder. If a Claude session runs `cd` into a sibling worktree and the change persists, later hooks write there, and `SessionEnd` deletes the file only there. Would the input's `cwd` or `$CLAUDE_PROJECT_DIR` be more stable?
- Q6: The plugin is installed for every Claude session. The hook creates `.jam-factory/agents/` and `.jam-factory/.gitignore` in every git repo where Claude runs, also for repos outside `config.json`, and the folder stays after `SessionEnd`. Is that intended?
- Q7: Does approval of a plan (`ExitPlanMode`) raise a `permission_prompt` notification? If not, a session that waits for plan approval shows as `working`.
- Q8: `PostToolUse` fires only for tools that succeed. If Claude Code sends failed tools to `PostToolUseFailure`, an approved command that exits non-zero keeps `blocked` until the next successful tool. Should `PostToolUseFailure` also write `working`?
