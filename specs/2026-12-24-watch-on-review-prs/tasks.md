# Tasks: session-20261224-1732-c76cb01

### T1: Server route for one watch
- source: plan task 1
- status: done
- commit: .@209a126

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

### T2: Wait script
- source: plan task 2
- status: done
- commit: .@743b16b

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

### T3: Submit mark
- source: plan task 3
- status: done
- commit: .@9cbc110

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

### T4: `/jam:rebase` follows the tracked branch
- source: plan task 4
- status: done
- commit: .@92cda82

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

### T5: Review skill waits, syncs and carries over
- source: plan task 5
- status: done
- commit: .@697eb3c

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

### T6: The wait works from a VM
- source: plan task 6
- status: done
- commit: .@8851bc3

The agent can run in a Lima VM, where `127.0.0.1` is the VM itself. It reaches `jam-factory-server` on the host as `host.lima.internal`, but the server's Host check in `app/core/src/server/mod.rs` answers 403. The user decided: the server accepts the host names in `allowedHosts` for `GET /api/watch` only.

**Files:**
- Modify: `app/core/src/server/mod.rs`, `app/server/src/main.rs`, `app/core/tests/server.rs`
- Modify: `claude-plugin/skills/review/wait-for-push.sh`, `app/tui/tests/wait_script.rs`
- Modify: `README.md`

**Server:**
- `Server::start` takes the allowed hosts as a new last parameter, `Vec<String>`. `app/server/src/main.rs` reads them once at start with `resolve_allowed_hosts(&home)` of `jam_factory_store::root`, and exits with its error like the port errors.
- A request passes the Host check when its `Host` is `127.0.0.1:{port}` or `localhost:{port}`, as today. A `GET` whose path is exactly `/api/watch` also passes when its `Host` is `{h}:{port}` for an allowed host `h`, ignoring case.
- Every other route, method and host still replies 403. The check of the path ignores the query.

**Script:**
- The host is the host name in `JAM_FACTORY_MCP_URL`, without the scheme, the port and the path. It is `127.0.0.1` when the variable is unset, holds no host name, or names `localhost`.
- The port does not come from `JAM_FACTORY_MCP_URL`, which holds the MCP port. It keeps its current source.
- A 403 gets its own reason: `the server refuses the host <host>: add it to allowedHosts and restart jam-factory-server`. The reason for no answer names the host and the port: `jam-factory-server does not answer on <host>:<port>`.
- Keep `--noproxy '*'`.

**Steps:**
- [ ] **Step 1: Write the failing server tests** in `app/core/tests/server.rs`, with `host.lima.internal` allowed: `GET /api/watch` with that Host and the server's port passes the check, and replies 404 for an unknown watch. It replies 403 with another port, with an unknown host, and with that Host when no host is allowed. With the allowed Host, `GET /api/notifications`, `GET /api/watch/x`, `GET /api/watchx`, `GET /dashboard.html` and `POST /api/notifications/dismiss` reply 403.
- [ ] **Step 2: Write the failing script tests** in `wait_script.rs`. Remove `JAM_FACTORY_MCP_URL` from the environment of every test first, because the VM sets it. `the_host_comes_from_the_mcp_url`: with `http://localhost:1/mcp`, the script calls the stub on the port of `JAM_FACTORY_PORT`. With a host name that does not resolve, such as `http://jam.invalid:1/mcp`, it prints `unavailable jam-factory-server does not answer on jam.invalid:<port>`. `a_refused_host_names_the_setting`: a server that always replies 403 gives the reason above. Update `a_closed_port_is_unavailable` to the new text.
- [ ] **Step 3: Run them.** They fail.
- [ ] **Step 4: Implement** the server part and the script part.
- [ ] **Step 5: Document.** In the README, correct the text in the review sessions section that says the wait does not work in a VM. In the VM section, say that `allowedHosts` also lets the wait of `/jam:review` call `GET /api/watch` of `jam-factory-server`, and that the server refuses its other routes under that host name. Say that a VM whose server uses another `port` must set `JAM_FACTORY_PORT` in the VM. Correct the sentence on the Host header near `allowedHosts` where it speaks of the MCP only.
- [ ] **Step 6: Run** `just check` and `just test` in `app/`. Expected: both pass.

### T7: A push can remove a local commit made during a round
- source: round 1 F1, F6
- status: done
- commit: .@4a9311f

**Problem (F1, must-fix):** Verify step 2 of `claude-plugin/skills/review/SKILL.md` (line 151) runs `git reset --hard {headRefOid}` when HEAD is `reviewedHead`. Step 10 (line 164) sets `reviewedHead` from `git rev-parse HEAD` at the end of the round. A commit the user makes during the round becomes `reviewedHead`, and the next push removes it from the branch.

**Problem (F6, should-fix):** Step 2 moves the branch, but only step 10 updates `reviewedHead`. When the round ends in between, HEAD is a former PR commit that is not `reviewedHead`. Example: the author pushes an empty commit, step 4 finds nothing to review, then the author force-pushes. The round then blocks with "the branch has commits that are not on the PR", which is false.

**Fix:**
- Add the field `syncedHead` to `session.json` of a review session: the full sha of the PR head that Verify step 2 last put the branch on. Document it next to `reviewedHead` in `claude-plugin/skills/take/state.md`.
- Step 2 sets `syncedHead` to `headRefOid` with `update_session` every time HEAD is the PR head after the step, before step 3. That includes the first round, a branch that needed no move, and a round that then finds nothing to review.
- Sub-step 3 resets only when HEAD is `syncedHead`. Use `git reset --keep {headRefOid}` in place of `--hard`, as `claude-plugin/commands/rebase.md` does.
- When `syncedHead` is missing and the branch needs a reset, block. The reason must not claim that the branch has local commits, because the skill cannot tell.
- `reviewedHead` keeps its meaning. It sets the scope and the wait's starting commit.
- Correct the README paragraph on a force-push in the review sessions section if it no longer matches.

**Check:** replay these cases with the exact git commands of the new step 2, on scratch repositories in a temporary folder, and report the result of each:
1. A local commit during a round, then a normal push: blocks, the commit stays.
2. An empty commit pushed, then a force-push: the branch moves to the new head.
3. A plain force-push after a round: the branch moves to the new head.
4. A normal push: fast-forward.

### T8: A round started by a push can block the session and its unposted comment
- source: round 1 F5
- status: done
- commit: .@59f4cad

**Problem:** A push moves a `done` session into **Verify** of `claude-plugin/skills/review/SKILL.md` with no action from the user. Steps 1 and 2 set `stage: blocked` on a dirty worktree, a PR that is not open or a failed sync, before any new round exists. The board posts a comment only at stage `done` (`app/core/src/server/submit.rs:200`), so the last round's comment can no longer be posted. If the PR was merged meanwhile, the session cannot leave `blocked`, because **Checks** step 3 stops on a PR that is not open.

**Fix:** When the wait started the round and step 1 or 2 stops it, leave `stage: done` and `blocked: null`. Tell the user why the round did not start, and that `/jam:review` runs it once the cause is fixed. When the PR is merged or closed, say that and name no next round. A round that the user starts keeps its current behaviour. State the rule once, not in each sub-step. Correct the README sentence that says the wait ends when the next round blocks.

### T9: The wait never works in the main checkout, and may not leave the sandbox
- source: round 1 F2, F7
- status: done
- commit: .@081b9e4

**Problem (F2):** The server registers watches only for linked worktrees (`linked_worktree`, `app/core/src/server/watch.rs:444`). The test `other_sessions_register_nothing` pins that. A review session in the main checkout gets a 404 from `GET /api/watch` forever. The session says it waits, reports `the board has no watch` after 10 minutes, and says that `/jam:review` starts the wait again. That fails the same way.

**Problem (F7):** **Wait** starts `wait-for-push.sh` without `dangerouslyDisableSandbox: true`. The script calls the server directly with `curl --noproxy '*'`. The sibling step in `claude-plugin/skills/review/submit.md` asks for the flag for `fetch-comments.sh`. With the sandbox on, the wait would fail after 10 minutes with a message that blames the server.

**Decision:** Skip the wait in the main checkout. Do not register a watch for it, because the server leaves the main checkout out on purpose.

**Fix**, in the **Wait** section of `claude-plugin/skills/review/SKILL.md`:
- Add a case that skips the wait: the worktree is the main checkout. It is when `git rev-parse --path-format=absolute --git-dir --git-common-dir` prints the same path twice. Tell the user that Jam Board watches only linked worktrees, and to run `/jam:review` again after a push.
- Run the script with `dangerouslyDisableSandbox: true` and `run_in_background: true`.
- In the README's review sessions section, say that the session waits only in a linked worktree.

### T10: The unposted comment of an earlier round can be lost
- source: round 1 F8, F9
- status: done
- commit: .@ed71631

**Problem (F8):** In `claude-plugin/skills/review/submit.md`, step 2 writes `submit.md` and step 3 then copies the unposted blocks of the last round into it. When the session stops between the two, the resume finds `submit.md` and skips steps 1 to 3 (line 7). The old findings are lost.

**Problem (F9):** Step 3 reads only `round-{N-1}/submit.md` (line 58). When a round was interrupted before its report, the resume starts round N+1, and the round before it holds no `submit.md`. A `--fix` round writes none either. The unposted comment of the earlier round is dropped without a message. The board posts only the latest round, so it cannot be posted.

**Fix:**
- When `{run directory}/submit.md` exists, skip only steps 1 and 2.
- Step 3 takes the highest round below N that has a `submit.md`. It carries that round's blocks over when the round has no `submitted.md`. Otherwise it goes on to step 4.
- Step 3 must be safe to run twice: it adds no block that the file already holds, and it keeps the `(duplicates removed)` first line first.
- Check the whole of `submit.md` for step references and sentences that the change makes wrong, and the README sentence on carrying over the last comment.

**Check:** walk through these cases on paper and report each: a resume between steps 2 and 3, a resume after step 4 removed a block, an interrupted round N-1, a `--fix` round in between, and a round N-1 that is posted.

### T11: The wait says a reopened PR is merged or closed
- source: round 1 F3
- status: done
- commit: .@3cc8345

**Problem:** `get_watch` in `app/core/src/server/watch.rs` returns the stored `ended` flag, and nothing clears it. `poll_main` skips ended watches, and `register` adds no second watch for the same PR. After a PR is closed and reopened, `/jam:review` runs a round, and the wait then says at once that the PR is merged or closed. Later pushes start no round.

**Fix:**
- In `poll_main`, clear `ended` on a watch whose PR is in the list of open PRs again, and store its head. Make no `gh pr view` call for a watch that is already ended.
- `poll_github` polls only the repos with a live watch when no GitHub user is set. Count the ended review watches too, so that a reopened PR is found. Do not count the ended own watches.
- In the **Wait** section of `claude-plugin/skills/review/SKILL.md`, on `ended`, run `gh pr view {pr} --json state` once. When the PR is open, tell the user that the board has not seen the reopened PR yet, and to run `/jam:review` again in about 5 minutes. Otherwise keep the current message.

**Tests**, written first: `an_ended_watch_stays_ended` pins the old behaviour. Change it so that an ended watch stays ended while its PR is not in the open list, with no `gh pr view` call. Add a test that a poll revives the watch when the PR is listed again, with the new head and `ended: false` in the reply of `GET /api/watch`. Run both cases with and without a GitHub user.

### T12: `/jam:rebase` can drop your own pushed commits and says you have none
- source: round 1 F4
- status: done
- commit: .@559eb63

**Problem:** `tracked` in `claude-plugin/scripts/stack.sh` (line 223) prints `rewritten` when the fork point is HEAD. `git merge-base --fork-point` reads the reflog of the remote branch, which also records the user's own pushes. When a coworker force-pushes without a commit the user pushed, the state is `rewritten`. `claude-plugin/commands/rebase.md` then says that the user has no commits of their own and runs `git reset --keep` without asking.

**Fix:**
- Add the state `dropped` to `stack.sh tracked`: the case of `rewritten`, when HEAD holds a commit by the user whose patch is not on the target. Find these commits with `git log --cherry-pick --right-only --no-merges {target}...HEAD`, limited to the author email in `git config user.email`. Match the email as fixed text. With no email set, count every such commit.
- A commit that the coworker rebased, with the same patch, does not count.
- In **Follow the tracked branch** of `rebase.md`, handle `dropped`: say that `{tracked}` was rewritten without these commits, list them, and ask before the reset. Without a yes, change nothing and stop. With a yes, do what `rewritten` does.
- In `rewritten`, correct the sentence that says the user has no commits of their own, so that it is true in every case left.
- Update the README and the usage text of `stack.sh` where they list the states or describe this case.

**Tests**, written first, in `app/tui/tests/stack_script.rs`: a user's pushed commit that a force-push leaves out gives `dropped`. The same commit rebased by the coworker gives `rewritten`. `a_force_push_is_rewritten_without_local_commits` still passes.
