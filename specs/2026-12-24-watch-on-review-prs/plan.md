# Re-review on push: implementation plan

**Goal:** After a review round of a coworker's PR, the open Claude session waits, and runs the next round when the author pushes.

**Architecture:** `jam-factory-server` already tracks the head of each reviewed PR. A new route exposes it. A shell script in the review skill polls that route and exits on a push, which wakes the agent. The skill then syncs the branch and loops back to its Verify section. Jam Board shows a second mark color when a comment is ready to post.

**Tech stack:** Rust (`app/core`, `app/tui`), POSIX `sh`, Markdown skills.

**Spec:** `spec.md` in the same session.

## Global constraints

- The agent polls the board's server. The wait script never calls `gh` or GitHub.
- The script calls the server every 30 seconds, and gives up after 10 minutes of failed calls in a row. It calls the host in `JAM_FACTORY_MCP_URL`, else `127.0.0.1`. Task 6 adds the host.
- The port comes from `JAM_FACTORY_PORT`, then `port` in `~/.jam-factory/config.json`, then `8731`.
- Shell scripts are POSIX `sh`, and work with the macOS and the GNU tools. They use no `jq`.
- Change only `claude-plugin/`, `app/`, `README.md` and `GLOSSARY.md`. The Codex, Gemini and Antigravity plugins hold their own copies of the skills and stay as they are.
- Comments follow the comment rules in `~/.claude/CLAUDE.md`: one sentence that says what the thing is or does.
- Skill, README and glossary text is plain English in short sentences, in the voice of the file it goes in.
- Run `just check` and `just test` in `app/` at the end of each task that changes `app/` or a script. Both must pass.

## Review focus

- The server restarts during a wait: the wait goes on. Task 2 tests it.
- A worktree path with a space or a `&`: the script finds the right watch. Task 2 tests it.
- The author force-pushes while the worktree holds a local commit: the round blocks and the commit survives. Task 5 states the rule.
- The board still reports an older head after a manual round: no empty round loops. Task 2 tests the ancestor and the ignored sha.
- `/jam:rebase` on a branch that I rebased locally after a push: nothing is replayed without my yes. Task 4 tests the state.

---

### Task 1: Server route for one watch

**Files:**
- Modify: `app/core/src/server/watch.rs`
- Modify: `app/core/src/server/api.rs`
- Test: the `tests` module of `app/core/src/server/watch.rs`, and `app/core/tests/server.rs`

**Interfaces:**
- Consumes: `Watches`, `Watch`, `query_field`, `pr_number`, `json_response`, all already used in `watch.rs`.
- Produces: `GET /api/watch?path=<worktree>&number=<N>`, which replies `{"ended":<bool>,"head":<string or null>}`, or 404. In Rust: `pub fn get_watch(watches: &Watches, target: &str) -> Response`.

- [ ] **Step 1: Write the failing tests** in `watch.rs`, with the existing helpers `watching`, `watch` and `path_query`:
  - `the_watch_route_gives_the_head_of_a_dismissed_watch`: a watch with head `bbb` and dismissed `bbb` replies 200 with `{"head":"bbb","ended":false}`.
  - `the_watch_route_reports_an_ended_watch`: a watch with `ended: true` replies 200 with `"ended": true`.
  - `the_watch_route_gives_a_null_head_before_the_first_poll`: a watch without a head replies 200 with `"head": null`.
  - `the_watch_route_needs_a_known_worktree_and_pr`: another path, another number, no `path`, no `number` and `number=x` each reply 404.
- [ ] **Step 2: Run them.** `cargo test -p jam-board-core watch_route` in `app/`. Expected: a compile error, because `get_watch` is missing.
- [ ] **Step 3: Implement** `get_watch`. It finds the watch by `worktree` and `number` in `watches.list()`. Prefer a live watch over an ended one for the same pair.
- [ ] **Step 4: Wire the route** in `api::get`: `["", "api", "watch"] => return watch::get_watch(watches, target)`. Add the route to the module doc of `watch.rs`. Add a test in `app/core/tests/server.rs` that an unknown watch replies 404 over HTTP.
- [ ] **Step 5: Run** `just check` and `just test` in `app/`. Expected: both pass.

### Task 2: Wait script

**Files:**
- Create: `claude-plugin/skills/review/wait-for-push.sh`, executable, like `fetch-comments.sh`
- Create: `app/tui/tests/wait_script.rs`, in the style of `app/tui/tests/stack_script.rs`, with the license header

**Interfaces:**
- Consumes: the route of Task 1.
- Produces: `wait-for-push.sh <worktree> <pr> <reviewed sha> [ignored sha]`. It prints exactly one line on stdout and exits 0: `pushed <sha>`, `ended` or `unavailable <reason>`. Wrong arguments print a usage line on stderr and exit 1.
- Environment, for the tests: `JAM_WAIT_INTERVAL`, the seconds between calls, default `30`. `JAM_WAIT_LIMIT`, the seconds of failed calls in a row before it gives up, default `600`.

**Behaviour:**
- Call the route with `curl -s -G --max-time 10 --data-urlencode "path=$1" --data-urlencode "number=$2"`, and read the HTTP status with `-w`.
- Take `head` and `ended` from the reply with `sed`. Accept the keys in any order.
- `ended: true` prints `ended`.
- A null head, the reviewed sha, the ignored sha, or a head that `git -C <worktree> merge-base --is-ancestor <head> <reviewed sha>` accepts means: keep waiting. Any other head prints `pushed <head>`. A sha that git does not know is a push.
- A failed connection, a 404 or any other status counts as a failed call. A 200 resets the count. The reasons are `jam-factory-server does not answer on port <port>`, `the board has no watch for PR <pr>` and `the server replied <status>`.

- [ ] **Step 1: Write the failing tests** in `wait_script.rs`. Use a temp git repository in a folder named `my w&t`, and a stub HTTP server on a free port that answers from a queue and repeats its last reply. Set `JAM_FACTORY_PORT`, `JAM_WAIT_INTERVAL=1` and `JAM_WAIT_LIMIT=2`. Each test fails when the script runs longer than 20 seconds.
  - `a_new_head_is_a_push`: replies the reviewed head, then a new sha. Prints `pushed <sha>`. The request's decoded `path` is the worktree and `number` is the PR.
  - `an_older_head_is_not_a_push`: replies the parent of the reviewed commit, then `ended: true`. Prints `ended`.
  - `the_ignored_head_is_not_a_push`: replies the ignored sha, then another sha. Prints the second.
  - `a_null_head_keeps_waiting`: replies `null`, then a new sha. Prints `pushed <sha>`.
  - `a_short_failure_does_not_end_the_wait`: replies 500 once, then a new sha. Prints `pushed <sha>`.
  - `a_missing_watch_is_unavailable`: always replies 404. Prints `unavailable the board has no watch for PR 12`.
  - `a_closed_port_is_unavailable`: no server. Prints the `does not answer` reason with the port.
  - `the_port_comes_from_the_config`: without `JAM_FACTORY_PORT`, with `HOME` set to a temp folder whose `config.json` holds `port`. Prints `pushed <sha>`.
- [ ] **Step 2: Run them.** `cargo test -p jam-board --test wait_script` in `app/`. Expected: every test fails, because the script is missing.
- [ ] **Step 3: Write the script.**
- [ ] **Step 4: Run** `just check` and `just test` in `app/`. Expected: both pass.

### Task 3: Submit mark

**Files:**
- Modify: `app/core/src/server/watch.rs`, `app/core/tests/server.rs`
- Modify: `app/tui/src/model.rs`, `app/tui/src/board.rs`, `app/tui/src/ui.rs`, `app/tui/src/help.rs`, and every `Row` and `Marks` literal in the tests
- Modify: `README.md`, `GLOSSARY.md`

**Interfaces:**
- Produces, on the server: `GET /api/notifications` gets `"toSubmit": [{ "repo", "number", "worktree" }]`. In Rust: `pub struct ToSubmit { repo, number, worktree }` and `Watches::to_submit(&self) -> Vec<ToSubmit>`.
- Produces, in the TUI: `Marks.to_submit: Vec<Mark>` with `#[serde(default, rename = "toSubmit")]`, and `Row.to_submit: bool`. `Row.marked` keeps its meaning.

**Behaviour:**
- `Watches::scan` finds the ready reviews and keeps them in `State`, in memory only. A review is ready when its session has `flow: review`, is not finalized, has `stage: done` and a `round` of 1 or more, and `list_files` lists `round-{round}/submit.md` and not `round-{round}/submitted.md`.
- `to_submit()` gives each live watch with a ready review for its number and worktree, while the worktree is on the watch's branch. Own watches count too.
- A row with `to_submit` shows `▲` in `Color::Magenta` after its PR number, also when it is `marked`. A row with only `marked` keeps the orange `▲`.
- `esc` works on `marked` only, as today.
- The new PR marks of pane 3 and of the Repos pane stay orange.

- [ ] **Step 1: Write the failing server tests** in `watch.rs`, with `SessionsStore`, `entry` and `checkouts`: `a_done_round_with_an_unposted_comment_is_to_submit`. It also asserts that `to_submit()` is empty when the round has a `submitted.md`, has no `submit.md`, when only an older round has an unposted comment, when `stage` is `verify`, when the watch is ended, and when the worktree is on another branch. Update the exact reply in `app/core/tests/server.rs` with `"toSubmit": []`.
- [ ] **Step 2: Write the failing TUI tests**: in `model.rs`, `Marks` reads `toSubmit` and defaults to empty without it. In `board.rs`, a row gets `to_submit` only when both the worktree and the PR number match. In `ui.rs`, `the_submit_mark_is_magenta` covers the mark alone and together with `marked`, and the legend test expects `▲ PR activity  ▲ review to submit` with an orange and a magenta triangle.
- [ ] **Step 3: Run them.** `cargo test --locked` in `app/`. Expected: they fail to compile.
- [ ] **Step 4: Implement** the server part, then the TUI part. Add the mark to the help page where it explains the marks or the `esc` key, in the style of the lines there.
- [ ] **Step 5: Document.** Glossary: `**Submit mark**: The magenta ▲ right of the PR number on a row of Jam Board whose review has a comment to post. Posting the comment clears it.` README: one short paragraph after the paragraph on the watch that starts with "Any live review session watches its PR".
- [ ] **Step 6: Run** `just check` and `just test` in `app/`. Expected: both pass.

### Task 4: `/jam:rebase` follows the tracked branch

**Files:**
- Modify: `claude-plugin/scripts/stack.sh`, `claude-plugin/commands/rebase.md`, `claude-plugin/commands/sync.md`
- Test: `app/tui/tests/stack_script.rs`
- Modify: `README.md`, `GLOSSARY.md`

**Interfaces:**
- Produces: `stack.sh tracked`. It fetches nothing. It prints `tracked: <branch or blank>`, `target: <full sha or blank>`, `fork: <sha or blank>` and `state: <state>`:

| State | Condition, first match wins |
|---|---|
| `none` | HEAD is detached, or `@{upstream}` does not resolve |
| `parent` | the branch is not the main branch, and its upstream is the recorded parent or the upstream of the recorded parent |
| `current` | the upstream is an ancestor of HEAD, or equal to it |
| `behind` | HEAD is an ancestor of the upstream |
| `rewritten` | `git merge-base --fork-point @{upstream} HEAD` prints HEAD |
| `diverged` | anything else |

`fork` is the output of `git merge-base --fork-point`, else of `git merge-base`.

- [ ] **Step 1: Write the failing tests** in `stack_script.rs`, with a bare remote and a branch pushed to it:
  - `a_branch_without_an_upstream_tracks_nothing`: `none`.
  - `a_branch_that_tracks_its_parent_uses_the_parent`: `parent`, for an upstream that is the local parent and for one that is the parent's remote branch.
  - `a_tracked_branch_reports_its_new_commits`: `current` after a push and with a local commit on top, then `behind` after someone else pushes and `git fetch`.
  - `a_force_push_is_rewritten_without_local_commits`: `rewritten` after a force-push and `git fetch`. With a local commit on top, `diverged`, and `fork` is the old remote tip.
  - `a_local_rebase_of_a_pushed_branch_is_diverged`: `diverged`.
  - Extend `the_hook_offers_the_rebase_after_a_sync` to expect `/jam:rebase me/a`. Add `the_hook_offers_the_main_branch_when_the_parent_is_gone`, which expects `/jam:rebase main`.
- [ ] **Step 2: Run them.** `cargo test -p jam-board --test stack_script` in `app/`. Expected: the new tests fail.
- [ ] **Step 3: Implement** `tracked` in `stack.sh`, with its usage line, and name the branch in the two hook messages that offer `/jam:rebase`.
- [ ] **Step 4: Change `rebase.md`.**
  - The description and the intro say: with no argument it brings the branch up to date with the branch it tracks, or with its parent when it tracks none. With a branch, it rebases onto that branch and makes it the parent.
  - Keep steps 1 to 3 of **Checks**. Step 4 becomes: with a branch, run `stack.sh show {branch}` and go to **Act on the state**. Without one, run `stack.sh tracked` and go to a new section, **Follow the tracked branch**:
    - `none` or `parent`: run `stack.sh show` and go to **Act on the state**.
    - `current`: tell me the branch holds everything on `{tracked}`. Run `stack.sh show`. When its state is `rebase` or `record`, tell me that `/jam:rebase {parent}` moves the branch onto its parent. Stop.
    - `behind`: run `git merge --ff-only {target}`. Show the old and the new HEAD. Stop.
    - `rewritten`: tell me the remote branch was rewritten and that I have no commits of my own. Run `git reset --keep {target}`. Show the old and the new HEAD. Stop.
    - `diverged`: show `git log --oneline {fork}..HEAD`, the commits the rebase replays. Tell me when they include commits that are already on the parent. Ask me to confirm. On yes, run `git rebase --onto {target} {fork}`, with the conflict and abort rules of **Rebase**. Show the old and the new HEAD. Stop. Without my yes, change nothing.
  - These paths do not record a parent.
  - In **Act on the state**, `gone` keeps its behaviour.
- [ ] **Step 5: Change `sync.md`.** The message offers `/jam:rebase {branch}`, with the branch that was synced.
- [ ] **Step 6: Document.** README: steps 2 and 3 of the stack section, the paragraphs on a refused and a merged parent, the `↓2` mark, the delete dialog paragraph and the command table. Name the parent wherever the text means a rebase onto the parent. Glossary: `**Tracked branch**: The remote branch that a local branch follows. /jam:rebase with no argument brings the local branch up to date with it.`
- [ ] **Step 7: Run** `just check` and `just test` in `app/`. Expected: both pass.

### Task 5: Review skill waits, syncs and carries over

**Files:**
- Modify: `claude-plugin/skills/review/SKILL.md`, `claude-plugin/skills/review/submit.md`
- Modify: `README.md`, `GLOSSARY.md`

**Interfaces:**
- Consumes: `wait-for-push.sh` of Task 2, with its three output lines.

- [ ] **Step 1: Sync.** Replace the pull in **Verify** step 2 of `SKILL.md`. Keep the check that the PR is `OPEN`. When HEAD differs from `headRefOid`:
  1. Run `git fetch {remote} refs/pull/{pr}/head`. The remote is `upstream` when `git remote` lists it, otherwise `origin`. When it fails, block with git's error.
  2. If `git merge-base --is-ancestor HEAD {headRefOid}` succeeds, run `git merge --ff-only {headRefOid}`.
  3. Otherwise, if HEAD is `reviewedHead`, the author rewrote the branch. Run `git reset --hard {headRefOid}`. Tell me the old and the new HEAD in one line.
  4. Otherwise set `stage: blocked` and `blocked: { "stage": "verify", "reason": "the branch has commits that are not on the PR: refresh it on Jam Board" }`. Stop.

  Step 1 of **Verify** already stops on a dirty worktree. Keep that order. Correct the text in **Checks** step 5 only where it no longer holds.
- [ ] **Step 2: Wait.** Add the section **Wait** after **Done**:
  - It runs after **Done** of a review session, and when **Verify** step 4 finds nothing new and `round` is above `0`.
  - Skip it with `--fix`, when the PR's author is me (`gh pr view {pr} --json author` against `gh api user --jq .login`), and when the CLI has no background tasks.
  - Run `${CLAUDE_PLUGIN_ROOT}/skills/review/wait-for-push.sh "{worktree}" {pr} {reviewedHead} [ignored sha]` with the **Bash** tool and `run_in_background: true`. Tell me in one line that the session waits for new commits on the PR. End the turn, and do not poll the task.
  - On `pushed {sha}`: re-read `session.json`. When `stage` is `done` and `reviewedHead` is the one the wait started with, tell me in one line that the author pushed, and go to **Verify** step 1. Otherwise tell me another session took the round, and stop.
  - On `ended`: tell me the PR is merged or closed. Stop.
  - On `unavailable {reason}`: tell me the reason, and that `/jam:review` starts the wait again. Stop.
  - When a `pushed {sha}` round finds nothing new in **Verify** step 4, start the wait again with that sha as the ignored sha.
  - A round started by a wait uses no commit hash and no `--full` from the first call.
- [ ] **Step 3: Fit the rest of `SKILL.md`.** Stop a wait that this session still runs before **Verify** step 1. **Verify** step 4 goes to **Wait** when `round` is above `0`, and stops as today when it is `0`. The end of **Done** goes to **Wait**, and tells me to run `/jam:review` after a push only when the wait is skipped. Add `Bash(*/skills/review/wait-for-push.sh *)` to `allowed-tools`. Add the wait to the `description`.
- [ ] **Step 4: Carry over.** In `submit.md`, add a step **Carry over the unposted comment** between **Write the comment** and **Drop the findings already on the PR**, and renumber the later steps and every reference to them, in `SKILL.md` too:
  - It runs when the round before this one, `round-{N-1}/`, has a `submit.md` and no `submitted.md`.
  - For each finding and question block of that file, read the code at HEAD. Skip the block when the problem no longer exists, or when this round's `submit.md` already reports it. Otherwise copy the block as written, and update its location when the code moved.
  - Keep the order: questions, then `must-fix`, `should-fix` and `nit`. Create the file when it does not exist.
  - Tell me the number of blocks it carried over.
  - The intro of `submit.md` says to skip the first steps when the file exists. Include the new step in that skip, so a resumed round does not carry over twice.
  - The rule "Write no `**[question]**` block. Only step 4 writes them" now also allows the copied blocks.
- [ ] **Step 5: Document.** README: the review sessions section says that the session waits after a round, what ends the wait, that it needs `jam-factory-server`, that a push takes up to about 5 minutes to show, that a force-push no longer blocks, and that an unposted comment carries over. Update the `/jam:review` rows that say to run it again after a push. Glossary: `**Review wait**: The time after a review round in which the open Claude session waits for new commits on the PR. A push starts the next round.`
- [ ] **Step 6: Check by reading.** Follow these paths through `SKILL.md` and `submit.md`, and check that each ends where it should: a first round then a push, a force-push, a force-push with a local commit, a push before the comment is posted, a merge during the wait, a server that is down, `--fix`, and `/jam:review` on a done session with nothing new. Run `sh -n` on the script, and `just test` in `app/`.

### Task 6: The wait works from a VM

Added after Task 5. The agent runs in a Lima VM and reaches the host as `host.lima.internal`. The server answers 403 to that host name. The text is in T6 of `tasks.md`.

## Check by hand after the last task

Install with `just install`. Review a test PR, push a commit, then force-push. Each push starts one round. The mark turns magenta after a round, and clears when the comment is posted.
