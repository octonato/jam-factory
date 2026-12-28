# Spec: re-review a PR when the author pushes

## Goal

After a review round of a coworker's PR, the Claude session stays open and waits. When the author pushes new commits, the same session updates the branch and runs the next review round.

Today the session goes idle after a round. The board marks the push, but I start the next round by hand. When the author force-pushed, the review also blocks until I refresh the branch on the board.

`/jam:rebase` also changes. With no argument, it brings the branch up to date with the branch it tracks.

## Goals

- A push to a reviewed PR starts the next round, with no question to me.
- A force-push by the author does not block the round.
- The agent learns about the push from the board's server.
- `/jam:rebase` with no argument uses the tracked branch. `/jam:rebase {branch}` uses the branch I name.
- Jam Board shows when a review comment is ready to post, in its own color.
- An unposted comment is not lost when a new round starts.

## Non-goals

- Posting the comment. I still post it with Submit on the board.
- Starting a round on a reply or a comment. The next round reads the replies, as `submit.md` does today.
- Waiting after the Claude session is closed. `/jam:review` starts the wait again.
- Waiting after `--fix`, in a build or vibe session, or on my own PR.
- Starting an agent from Jam Board on a push.

## Constraints

- The review skill has `disable-model-invocation: true`. The agent cannot call `/jam:review` itself. It loops back to the skill's **Verify** step.
- The server polls GitHub every 5 minutes, so a round starts up to about 5 minutes after the push.
- `GET /api/notifications` is not enough for the wait. It hides a push that I dismissed with `esc`, and it leaves out a merged PR.
- `/jam:rebase` with no argument is what the stack messages offer today. They must keep moving a child worktree onto its parent.

## Approaches

1. **The agent polls GitHub** with `gh pr view`. It changes only the plugin, but repeats a check the server already makes.
2. **The agent polls the board's server.** No extra GitHub polling. It needs the server running and one new route.
3. **The board types `/jam:review` into the agent's Rex terminal.** Jam Board must be open and must know which terminal holds the agent. It can type into a prompt I am writing.

I picked approach 2. The board already detects the push.

## Design

### 1. Server route

Add `GET /api/watch?path=<worktree>&number=<N>` to `app/core/src/server/watch.rs`.

- It replies `{ "head": "<sha>" | null, "ended": true | false }` from the watch of that PR in that worktree.
- `head` is the last PR head the server saw. A dismissal does not change the reply.
- It replies 404 when there is no such watch, or a query field is missing.

### 2. Wait script

Add `claude-plugin/skills/review/wait-for-push.sh <worktree> <pr> <reviewed sha> [ignored sha]`.

- It calls the route every 30 seconds. The host name is the one in `JAM_FACTORY_MCP_URL`, so the script also works in a VM. Without that variable, it is `127.0.0.1`.
- The server accepts the host names in `allowedHosts` for `GET /api/watch` only. Every other route still accepts only `127.0.0.1` and `localhost`.
- It finds the port as the server does: `JAM_FACTORY_PORT`, then `port` in `~/.jam-factory/config.json`, then the default.
- It prints one line and exits:
  - `pushed <sha>`: the head is not the reviewed commit, not the ignored one, and not an ancestor of the reviewed commit.
  - `ended`: the PR is merged or closed.
  - `unavailable <reason>`: every call failed for 10 minutes in a row. A server restart does not end the wait.
- The ancestor check covers a server that has not polled since the review pulled the newest commits.

### 3. Review skill

**Wait**, a new section of `claude-plugin/skills/review/SKILL.md`, runs after **Done** of a review session. It does not run with `--fix`, or when I am the PR's author.

1. Start the script as a background task, with `reviewedHead` as the reviewed sha. Tell me in one line that the session waits for new commits.
2. When the task ends, act on its line:
   - `pushed`: re-read `session.json`. If `stage` is `done` and `reviewedHead` is still the one the wait started with, go to **Verify** step 1. Otherwise another session ran a round: tell me and stop.
   - `ended`: tell me the PR is merged or closed. Stop.
   - `unavailable`: tell me the reason, and to run `/jam:review` to wait again. Stop.

The other changes in the skill:

- When **Verify** step 4 finds nothing new on a session with a finished round, it goes to **Wait** and does not stop. If a `pushed` line led there, it passes that sha as the ignored one.
- Before a round starts, stop a wait that still runs in this session.
- A round that blocks ends the loop. I fix the cause and run `/jam:review`, as today.
- The closing text of **Done** no longer tells me to run `/jam:review` after a push when the session waits.

### 4. Sync with the PR

**Verify** step 2 updates the branch to the PR head. The worktree is clean at this point, because step 1 checks it.

1. If HEAD is `headRefOid`, go on.
2. Fetch `refs/pull/{pr}/head` from the remote. This also works for a PR from a fork.
3. If HEAD is an ancestor of `headRefOid`, fast-forward to it.
4. If HEAD is `reviewedHead`, the author rewrote the branch and I have no commits of my own. Run `git reset --hard {headRefOid}`. Tell me the old and the new HEAD in one line.
5. Otherwise block, as today. The branch holds commits that are not on the PR.

Step 3 of **Verify** keeps its rule: a round reviews only the new commits, or the whole PR after a rewrite or a merge.

### 5. `/jam:rebase`

With no argument, `claude-plugin/commands/rebase.md` follows the tracked branch, `@{upstream}`:

- **No tracked branch, or the tracked branch is the remote branch of the parent**: rebase onto the parent, as today.
- **HEAD equals the tracked branch, or is only ahead of it**: tell me the branch is up to date with it. Stop.
- **HEAD is behind it**: fast-forward.
- **Both have commits, and HEAD is an old tip of the tracked branch**: the remote was rewritten and I have no commits of my own. Reset the branch to the tracked branch. `git merge-base --fork-point` finds this case.
- **Both have commits, and some are mine**: show me the commits the rebase replays, ask me to confirm, then rebase onto the tracked branch.

The first case also covers a new worktree, which starts with no tracked branch.

With a branch, it works as today: `/jam:rebase main` rebases onto `main` and records it as the parent.

The stack messages name the parent. `sync.md` and the hook of `stack.sh` offer `/jam:rebase {parent}`. When the parent is gone, the hook offers `/jam:rebase {main branch}`.

### 6. Carry over an unposted comment

The board posts only the latest round. A new round would leave the unposted comment of the round before it behind.

In `claude-plugin/skills/review/submit.md`, add a step before the duplicates check. When the previous round has a `submit.md` and no `submitted.md`:

- Copy each of its finding and question blocks into the new `submit.md`, unless the problem no longer exists at HEAD or the new file already reports it.
- Keep the blocks as written, with an updated location when the code moved.
- Tell me how many blocks it carried over.

Each round carries over from the one before it, so nothing is lost over several unposted rounds.

### 7. Submit mark

Jam Board shows a magenta `▲` after the PR number when a review comment is ready to post. The orange `▲` keeps its meaning: PR activity.

- **Condition**: the same as the Submit button. The review session is `done`, and its latest round has a `submit.md` and no `submitted.md`.
- **Server**: `GET /api/notifications` gets a `toSubmit` list of `{ repo, number, worktree }`. The watch thread refreshes it on each 5 second scan.
- **Both at once**: the magenta mark wins. After I post, the orange mark shows again if there is still activity.
- **Clearing**: posting the comment clears it. `esc` does not.
- **Legend and help page**: add `▲ review to submit`.

### 8. Documentation

- `README.md`: the wait, the submit mark, the new `/jam:rebase` behaviour, the stack steps and marks that name `/jam:rebase`, and the command table.
- `GLOSSARY.md`: add **Review wait**, **Tracked branch** and **Submit mark**.

## Tests

- `watch.rs`: the route's reply for a live watch, a dismissed watch, an ended watch, no watch and missing query fields.
- `wait-for-push.sh`, against a stub server: a new head, the reviewed head, an ancestor, the ignored head, an ended PR and a server that never answers. The test shortens the poll interval and the failure limit through environment variables.
- `stack_script.rs`: the hook names the parent, or the main branch when the parent is gone.
- `watch.rs` and `tests/server.rs`: `toSubmit` for a round that is ready, posted, without a comment, and not `done`.
- `board.rs` and `ui.rs`: the color of the mark for activity, for a comment to submit, and for both.
- By hand: review a test PR, push a commit, then force-push. Check that each push starts one round, and that an unposted finding reaches the next comment.

## Decisions

- The re-review syncs to the PR head and does not rebase onto `main`. The review then covers exactly what is on GitHub.
- `/jam:rebase` uses the tracked branch by default, and another branch only when I name it.
- New commits start a round. Replies do not.
- The agent polls the board's server, not GitHub.
- An agent in a VM may call one route of the board's server, `GET /api/watch`, through a host name in `allowedHosts`. I decided this after T5, because my agents run in a Lima VM.

## Assumptions

- The review skill syncs by PR number and does not call `/jam:rebase`. A PR from a fork can have no usable tracked branch.
- The re-review asks me nothing, except in `interactive` mode, which asks about extra reviewers as today.
- The wait starts when the round is done, even if I have not posted its comment yet. The next round carries the comment over.
- The "notification dot" I asked to recolor is the `▲` after the PR number, not the `●` of the agent session. The `▲` stays when the Claude session is closed.
- The submit mark is magenta. The Jam Board page gets no new mark, because it already shows the Submit button.
- `/jam:rebase` asks before it replays my commits onto the tracked branch. After I rebase a pushed branch locally, a replay onto the old remote history would be wrong.
- After a wake-up, the skill still calls `gh pr view` once, as every round does today.
- The wait runs only in Claude Code.
