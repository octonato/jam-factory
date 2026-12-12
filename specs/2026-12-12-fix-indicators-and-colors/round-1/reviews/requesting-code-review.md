## Review: 03e448a..154d5a9 (agent dots from Claude Code hooks)

I reviewed the whole diff in one pass. I ran the tests, clippy and fmt in a detached worktree at 154d5a9, which I have since removed. The checkout is unchanged.

- **Tests:** 264 of 265 pass. The 8 hook integration tests in `app/tui/tests/agent_state_hook.rs` all pass. The one failure is `poll::tests::a_poll_sends_the_agent_states`. It fails only because my worktree was under `/tmp` (see the last nit).
- **Lint and format:** `cargo clippy --all-targets --locked -D warnings` and `cargo fmt --check` are clean.

### Strengths
- The cause is right. Rex `program_status` only covers the board's own Rex session. A hook-written file in the worktree works across Rex sessions and needs no factory session.
- `claude-plugin/hooks/agent-state.sh` is careful:
  - It writes through a temp file and `mv` in the same folder, so updates are atomic.
  - It checks `session_id` against a whitelist before both write and `rm`, which blocks path traversal.
  - It sends stdout and stderr to `/dev/null`. `SessionStart` and `UserPromptSubmit` stdout would otherwise go into Claude's context.
  - It always exits 0, so it never blocks Claude.
  - It keeps `started` across writes.
- The self-ignoring `.jam-factory/.gitignore` keeps `git status` clean, and a test proves it.
- The hook tests run the real script against real git repos, with the user's git config isolated. They cover subfolders, bad ids, running outside git and leftover temp files.
- `app/tui/src/agents.rs` is a small, tolerant reader:
  - It skips bad JSON, unknown states and non-`.json` files (including `*.json.tmp.$$`).
  - Its order is deterministic: by `started`, then by file name.
- UI tests cover the 5-dot cap, the order, the colours, the blank working dot keeping its place, dimmed hidden rows, the legend colours and the column width.
- Removing `agents.lua` and the `rex do` call takes out a fragile dependency. `NO_AUTOSTART` goes back to private.
- `GLOSSARY.md` updates **Action mark** and **Agent mark** and adds **Agent state file**, as `AGENTS.md` requires.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

**1. The hook writes nothing in a VM that shares only the worktree folder.**
- Where: `claude-plugin/hooks/agent-state.sh:19`.
- What's wrong: `root=$(git rev-parse --show-toplevel) || exit 0` needs git to resolve the linked worktree's `.git` file. That file reads `gitdir: <host path>/main/.git/worktrees/<name>`, and that path is missing when only the worktree is mounted.
- Evidence: `/tmp/claude-502/s/693251627186/scratchpad/vm_test.sh` builds a main repo and a linked worktree, then hides the main repo. `git rev-parse` prints `fatal: not a git repository`, the hook exits 0 and no `.jam-factory/` is created. With the main repo present, the same run writes `abc-123.json`.
- Why it matters: the spec names this setup explicitly, so for those users the mark never shows. A VM that maps file owners differently can also trip git's `safe.directory` check, with the same result.
- Note: the README's Lima setup mounts the whole `~/Sources/octonato` tree at the same path, so it works there. Please confirm whether "shares only the worktree folder" is meant literally.
- Fix: find the root without git. Walk up from `$PWD` (or the input's `cwd`) to the first folder that holds a `.git` entry, file or folder. Stop at `/`.

**2. Other tool calls overwrite `blocked` with `working` while a prompt is still open.**
- Where: `claude-plugin/hooks/hooks.json:45` (`PostToolUse`, no matcher, writes `working`).
- What's wrong: subagent tool calls fire `PostToolUse` with the parent's `session_id`.
- Scenario: Claude runs parallel subagents and one stops at a permission prompt (`Notification` writes `blocked`). The others keep finishing tools, so the file goes back to `working` within seconds. The dot then blinks green while Claude waits for the user. Parallel tool calls in the main thread can race the same way.
- Why it matters: `blocked` is the state the user most needs to see, and this project's workflow uses parallel subagents a lot.
- Fix: this needs some design. For example, let `PostToolUse` turn `blocked` into `working` only for the tool that raised the prompt. `PermissionRequest` carries the tool details. Always clear `blocked` on `UserPromptSubmit` and `Stop`.

**3. An interrupted turn keeps its last state.**
- Where: `hooks.json:55` (`Stop`).
- What's wrong: the Claude Code hooks reference says `Stop` does not run when the user interrupts.
- Scenarios:
  - The user presses Esc while Claude works: the dot keeps blinking as `working` until the next prompt.
  - The user rejects a permission prompt with "No (esc)": the dot stays orange `blocked`.
- Why it matters: the board says the agent is busy or waiting when it has stopped. This is not the accepted "session died" case, because the session is still alive.
- Fix: there is no interrupt hook. A partial fix is to map `Notification` with matcher `idle_prompt` to `done`, which corrects the dot after about 60 s. First check that `idle_prompt` does not also fire while an `AskUserQuestion` is open. If it can't be fixed, document it next to the stale-dot caveat.

**4. Greedy `sed` can pick the wrong `session_id`.**
- Where: `agent-state.sh:13`.
- What's wrong: `.*"session_id"` matches the last `"session_id"` key in the input. Tool inputs and outputs are objects inside the hook JSON, so their keys are not escaped.
- Evidence: `/tmp/claude-502/s/693251627186/scratchpad/sid_test.sh` feeds a `PostToolUse` input with `"tool_input":{"session_id":"other-1"}`. The `sed` prints `other-1`, not `abc-123`.
- Effect: any MCP tool with a `session_id` argument writes a phantom `other-1.json` that no `SessionEnd` ever removes, so a permanent extra dot appears. The real session also misses that update. Rex's own API uses `session_id`, so a Rex or terminal MCP server would trigger this.
- Fix: take the first match, e.g. `grep -o '"session_id"[[:space:]]*:[[:space:]]*"[^"]*"' | head -n 1`. Claude Code writes `session_id` first.

#### Minor (Nice to Have)
- **nit:** `hooks.json:3`. `SessionStart` has no matcher, so it also fires with source `compact`. An auto-compact in the middle of a turn shows `idle` until the next tool finishes. A manual `/compact` turns `done` into `idle`. Fix: add matcher `startup|resume|clear`.
- **nit:** `app/tui/src/poll.rs:98` and `:153`. When `api.repos()` fails, `worktrees` is empty and the cycle sends `Update::Agents(empty)`. The feed keeps the last rows on failed calls, but every dot disappears for that cycle. A `jam-factory-server` restart is enough to cause it. Before this change, agent states did not depend on the server. Fix: skip the `Agents` update when the repo call fails, or reuse the last worktree list.
- **nit:** `poll.rs:654`. `working_worktree()` uses `tempdir_in(CARGO_MANIFEST_DIR)` to stay outside the temp folders. In a checkout under `/tmp/`, `/private/tmp/` or `/var/folders/`, `without_temp_worktrees` drops the path and the test fails. I reproduced this. Agent worktrees in those folders are exactly what `model.rs` filters out.

### Questions (design, not findings)
- The `jam` plugin is installed for every Claude session, so the hook creates `.jam-factory/agents/` and `.jam-factory/.gitignore` in every git repo where Claude runs. That includes repos not in `config.json`, and machines of plugin users who don't run Jam Board. The folder stays after `SessionEnd`. Is that intended?
- The hook resolves the root from the process cwd. If Claude Code runs hooks in its current folder after a Bash `cd` into another worktree, the states land there. `SessionEnd` then removes only one file. Would the input's `cwd` or `$CLAUDE_PROJECT_DIR` be more stable?
- Does plan-mode approval (`ExitPlanMode`) raise a `permission_prompt` notification? If not, waiting for plan approval shows as `working`.
- `PostToolUse` only fires for successful tools. If Claude Code sends failed tools to `PostToolUseFailure`, an approved Bash command that exits non-zero keeps `blocked` until the next successful tool. Should `PostToolUseFailure` also map to `working`?

### Declined to judge
- Codex agents no longer show: the spec covers only Claude Code sessions.
- The `Error` state and the red dot are gone: the spec lists four states.
- No overflow mark beyond 5 dots: the spec says "at most 5".
- Stale dots from crashed or killed sessions: the spec accepts them.
- Main-checkout lines get no dots: the spec talks about worktree rows, and the main line had no agent cell before.
- Windows or a missing POSIX `sh`: not part of the spec's environment.
- `▲●○` are ambiguous-width in CJK terminals: sibling code already uses `●`.
- The legend sits in the pane's bottom border, not the app footer: a reasonable reading of "Worktrees pane's footer".
- The legend text may pick up bold from the focused border style: cosmetic.
- Clock skew between VMs can misorder dots of sessions on different machines: an edge the spec does not cover.
- Cost of one `sh` + `git` + `sed` + `mv` per tool call: small, and not a stated constraint.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The design is right and the code is clean and well tested. But the hook misses the stated VM requirement (#1). The blocked and interrupt cases (#2, #3) show wrong states in common workflows. The `session_id` parse can create permanent phantom dots (#4).
