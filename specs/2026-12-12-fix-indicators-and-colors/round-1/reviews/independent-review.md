NEEDS WORK

## Findings

1. **should-fix**: a FIFO or symlink can freeze the board. `app/tui/src/agents.rs:77` (`session`, called from `agents.rs:60`) opens every `*.json` entry in `.jam-factory/agents/` with `fs::read_to_string`. The read follows symlinks, opens FIFOs and has no size limit. It runs on the poll thread (`app/tui/src/poll.rs:153`), and that thread also sends the PRs, marks, Rex and error updates. An agent in the VM can write to the worktree, and the README guards the host against such agents. Two attacks follow:
   - A FIFO named `x.json` blocks the poll thread.
   - A symlink `x.json -> /dev/zero` makes the read grow without bound. NUL bytes are valid UTF-8, so the read never fails.

   In both cases the board stops refreshing and shows no error.
   - Evidence: a probe test in a throwaway worktree ran `mkfifo .jam-factory/agents/x.json` and then called `agent_states` on a thread. The call had not returned after 2 s, and the test failed with `agent_states blocked on the FIFO for 2 s`. I did not run the `/dev/zero` case.
   - Possible fix: skip any entry whose `symlink_metadata` is not a regular file, and cap the read size.

2. **nit**: a nested `session_id` key writes a ghost state file. At `claude-plugin/hooks/agent-state.sh:13`, the greedy `.*"session_id"` takes the last `"session_id"` key in the hook input, not the first. Some `PostToolUse` inputs have a nested `session_id` key, in `tool_input` or in a structured `tool_response`. For those, the hook writes a second state file named after the nested value. `SessionEnd` never deletes that file, so the row keeps a stale dot. Probe: the input `{"session_id":"abc-123",…,"tool_input":{"session_id":"other-1"}}` wrote `other-1.json`.

3. **nit**: compaction resets the state to `idle`. At `claude-plugin/hooks/hooks.json:3`, `SessionStart` has no matcher, so it also fires with source `compact`. An auto-compaction during a turn writes `idle`, and the dot stops blinking until the next tool finishes. The matcher `startup|resume|clear` avoids this.

4. **nit**: a server outage clears every dot. When the repos call fails, `poll.rs:98` gives an empty worktree list, and `poll.rs:153` then sends an empty agents map. The feed keeps the last rows, but every dot disappears for the whole outage. The base read the agent marks from Rex, so they stayed during an outage. The test `a_down_server_sends_only_marks_rex_and_the_error` now pins the new behaviour.

5. **nit**: a poll test fails when the checkout is in a temp folder. At `poll.rs:654`, `a_poll_sends_the_agent_states` puts its worktree under `CARGO_MANIFEST_DIR`. From a checkout under `/tmp/`, `/private/tmp/` or `/var/folders/`, `Repo::without_temp_worktrees` drops that worktree, and the test fails. `app/tui/src/model.rs` lists those folders as the ones that hold agent worktrees. Observed: in a worktree under `/tmp`, 254 tests passed and this one failed. It passes from the real checkout.

## Questions

1. **Hook working directory.** `agent-state.sh:19` finds the worktree from the hook's current folder. Suppose a Claude session `cd`s into a sibling worktree with the Bash tool and the folder change persists. Later hooks then write into the sibling worktree, and `SessionEnd` deletes the file only there. After a normal exit, one of the two worktrees keeps a stale dot. `$CLAUDE_PROJECT_DIR` does not change when the session changes folder. I could not check Claude Code's hook folder here. Can this happen in your setup?
2. **State gaps from the hook set.** Three cases show the wrong state:
   - Claude Code does not run `Stop` after a user interrupt (Esc). The dot keeps blinking `working` while the session waits for the user.
   - After the user approves a permission prompt, the dot stays `blocked` until the tool ends. For a build, that can take minutes.
   - With a question still open, a `PostToolUse` from a background or parallel subagent turns `blocked` into `working`.

   Do you accept these? A `Notification` hook that maps `idle_prompt` to `done` could fix the first case after about 60 s, if Claude Code sends that notification after an interrupt.
3. **VM that mounts only the worktree.** In a linked worktree, `.git` is a file that points into the main checkout. If the VM mounts only the worktree folder, `git rev-parse --show-toplevel` fails and the hook writes nothing. Probe: `fatal: not a git repository`, exit 128, and no `.jam-factory` folder. The README's Lima setup mounts the whole source tree, so git works there, and the agent needs git anyway. Must a VM that mounts only the worktree work too?

## Verification

- Target: commit range `03e448a..154d5a9` (4 commits). I reviewed it at `154d5a9191b8a88182866c77cc4874fb77214b0e`.
- Throwaway worktree at `154d5a9`, under `/tmp`:
  - `cargo +1.95.0 test` in `app/tui`: 254 passed, 1 failed. The failure is the location-dependent test in finding 5.
  - `cargo clippy --all-targets --locked -- -D warnings`: clean.
  - `cargo fmt -- --check`: clean.
- The checkout, which is clean at `154d5a9`, built with a fresh target folder in the scratchpad: lib tests 255 passed, bin tests 2 passed, `app/tui/tests/agent_state_hook.rs` 8 passed. The poll test created and removed its temp folder under `app/tui`, and `git status` stayed clean afterwards.
- A probe script ran `agent-state.sh` against two inputs: a nested `session_id`, and a linked worktree whose main checkout was hidden. The results are finding 2 and question 3.
- A FIFO probe test in the throwaway worktree gave finding 1. The throwaway worktree is removed.
- `hooks.json` parses with jq, and each of its 7 events maps to the intended state.
- Test integrity: the changed tests follow behaviour the change removes (the Rex `do` call and the `Error` state). No other assertion is weakened.
- Scope: every changed file belongs to the task.
- Project rules: `GLOSSARY.md` updates **Action mark** and **Agent mark** and adds **Agent state file**. That follows `AGENTS.md`.
