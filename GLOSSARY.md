# Glossary

The terms of Jam Board, the Jam Board page and the workflow around them. An alias in parentheses names the same thing.

## Workflow

**Main checkout**: A repository clone listed in `repos` in `~/.jam-factory/config.json`, at its `location`. Jam Board and the Jam Board page list it with its linked worktrees.

**Worktree**: A linked git worktree of a main checkout, in a sibling folder. It holds one feature branch.

**Parent**: The branch a worktree's branch starts from. It is the base of the worktree's sessions.

**Child worktree**: A worktree whose parent is the branch of another worktree.

**Stack**: A worktree whose parent is the main branch, its child worktrees, their child worktrees and so on.

**Stack file**: The file `{worktree}/.jam-factory/stack.json`. It holds the parent of the worktree's branch, the commit the branch starts from and the branch's sync point.

**Sync point**: The commit of a parent that its child worktrees rebase onto. `/jam:sync` sets it to HEAD of the parent.

**Tracked branch**: The remote branch that a local branch follows. `/jam:rebase` with no argument brings the local branch up to date with it.

**Session**: One run of the factory on one branch. The Jam Board page shows its stages and files.

**Session type**: What a session does. Its `flow` in `session.json` sets it:

- **Build**: `/jam:take` takes one change through spec, plan, implement, verify and triage.
- **Vibe**: `/jam:just-vibe` runs a quick task with no spec, plan or review. `/jam:review --fix` and `/jam:feedback` also start one for the work already on a branch that has no live session.
- **Review**: `/jam:review` reviews a coworker's PR and writes a PR comment. It starts a review session on a branch with no live session, or for the PR you name.
- **Walk**: `/jam:walk-through` explains a code path or a change, one step at a time.

**Live session**: A session that is not finalized. A branch holds at most one live build or vibe session and one live review session.

**Finalized session**: A build or vibe session with `finalized: true`, set by `/jam:finalize-session`. It stays at `done` and on the Jam Board page, and frees its branch for a new session.

**Review wait**: The time after a review round in which the open Claude session waits for new commits on the PR. A push starts the next round.

**Spec folder**: The folder of a repo, set by `specDir` in its `repos` entry, that receives the Markdown files of its committed sessions.

**PR setting**: The choice, set by `prEnabled` in a repo's `repos` entry, of how its branches reach the base. With `true`, the default, a branch goes through a PR. With `false`, `/jam:finalize-session` squash-merges it into the base.

**PR draft**: The PR title and description the factory writes for a branch. It lives in the worktree's `.jam-factory/drafts/pr.md`, and in the `pr.md` of the branch's build or vibe session when there is one. The terminal and the Jam Board page open GitHub's new-PR form filled with it.

**Issue draft**: The title and body that `/jam:gh-issue-create` or the deferred walk writes for a GitHub issue. It lives in the worktree's `.jam-factory/drafts/issue-{short-title}.md`. Its link opens GitHub's new-issue form filled with it.

**Deferred walk**: The step of `/jam:finalize-session` that goes through the session's deferred findings, one by one. For each one, I decide to fix it, dismiss it, keep it or open an issue for it. A kept finding is marked reviewed, and later walks skip it.

## Journal

**Agent journal**: The daily Markdown file of an org that holds one journal block per build, vibe or review session. It lives at `{root}/{org}/_journal/{YYYY-MM}/{YYYY-MM-DD}-{org}-agent.md`.

**Dev journal**: The daily Markdown file of an org that holds short lines linking to the sessions' journal blocks. A review round gets its own line, and every other session one line per day. It sits next to the agent journal of the same day, as `{YYYY-MM-DD}-{org}-dev.md`.

**Journal block**: The section of the agent journal that records one session: its request, a summary of the discussions, its deferred findings and its GitHub links. It stays in the agent journal of the day the session started.

**Continuation stub**: A one-line block in a later day's agent journal that links back to a session's journal block. The factory adds it, once per day, when the session writes to its journal on a later day.

## Jam Board page

**Jam Board page** (browser page): The page `dashboard.html` that `jam-factory-server` serves and that I open in a browser. It shows sessions, worktrees and PRs.

**Home page** (main page): The page that the Jam Board page opens on. It shows one repo tile per main checkout, grouped by org under a title. Orgs come in alphabetical order, tiles in config order.

**Repo tile**: The card of one main checkout on the home page. It shows the repo's name, version and counts, and opens its PRs page. The name is the config `name`, else the GitHub name.

**PRs page**: The page of one main checkout. It lists its open PRs and its worktrees without a PR.

**Session mark**: The document icon on a PRs page row whose worktree has live sessions, and on each repo tile. Its color shows whether the sessions are done, ongoing, blocked or waiting for you.

**PR page**: The page of one open PR that no worktree holds. It shows the PR's card and a link to the PR on GitHub.

**Worktree page**: The page of one worktree. It shows the worktree card, the bar and the selected session item. It opens on its first session item, or shows `no sessions` when the bar has no item.

**Worktree card**: The top of the worktree page. It shows the worktree, or its PR as the PRs page shows it, and its GitHub link.

**Bar**: The row of the Jam Board page under the worktree card. It holds one item per live session.

**Sidebar**: The left column of the worktree page while a session item is selected. It holds the session strip and the session timeline.

**Session strip**: The facts of the selected session, as pills.

**Session timeline**: The nodes of the selected session, top to bottom, with a label before each round.

**Node**: One point on the session timeline, such as `spec`, `review` or `triage`. Its state shows whether it is done, running, waiting for you, blocked or next. Click it to open its file in the viewer.

**Viewer**: The pane right of the sidebar. It shows the file of the selected node.

**Submit**: The Jam Board page action that posts a review round's PR comment on GitHub as a comment review. It records the post in `round-N/submitted.md` and opens the posted review on GitHub.

**Follow-up question**: A question in a review round's comment about a finding of the last posted round that the PR author neither addressed nor answered. The factory asks it once.

**Watch**: The server's record of a PR being reviewed in a linked worktree, including its submitted reviews and acknowledged commit and comment activity. Submitted reviews still count after their sessions are finalized. The watch ends when the PR is merged or closed, or its worktree is removed. It starts again when the PR is reopened.

**Reviewed chip**: The chip on a PR row and a worktree card when a review of the PR posted its comment through the Jam Board page from the PR's worktree, including a finalized review. It turns orange with a bell when new commits or comments need attention. Dismissing the action mark in Jam Board acknowledges the activity.

**Notification bell**: The orange bell that marks new commits or comments on a PR you review. It shows in the reviewed chip, on a PR row without one, and on a repo tile for any of its PRs.

## Jam Board

**Jam Board** (board): The terminal app `jam-board`. It shows my worktrees and the PRs I review, and opens them in my tools.

**Worktrees pane**: The top pane of Jam Board. It lists every linked worktree, mine and the ones that hold other people's PRs, under the main line of its repo.

**Repos pane**: The bottom left pane of Jam Board. It lists the main line of each repo, with its PR, worktree and Rex session counts and its version.

**Main line**: The line of a repo's main branch in a pane of Jam Board. In the Worktrees pane, it heads the rows of its repo. It lists its repo's PRs or issues in pane 3 and creates worktrees.

**Stack line**: The line above the worktrees of a stack in the Worktrees pane. It shows the stack's name, its number of worktrees and its most urgent need. The selection skips it.

**Stack mark**: The mark after a branch in the Worktrees pane that tells what the worktree needs next in its stack: `✓` nothing, `↓` a rebase, `↑` a sync, `✗` a new sync after a rewrite, `…` a sync of its parent.

**Hidden worktree**: A worktree that Jam Board leaves out of the Worktrees pane. A main line whose rows are all hidden is left out too. `~/.jam-factory/tui-hidden.json` keeps the hidden worktrees and the hidden repos.

**Hidden repo**: A repo that Jam Board leaves out of the Repos pane. Its worktrees stay in the Worktrees pane. Jam Board's server polls GitHub for it only while it has a linked worktree.

**Pane 3**: The bottom right pane of Jam Board. It shows the repo selected in the Repos pane in two tabs, the PRs tab and the Issues tab. Its title names both tabs and highlights the active one.

**PRs tab**: The tab of pane 3 that lists the open PRs of the repo, without the PRs a worktree holds. It checks out a PR into a worktree and opens it in Rex, and can start a review there.

**Issues tab**: The tab of pane 3 that lists the 20 most recent open issues of the repo. It opens an issue in the issue modal or on GitHub, and creates a worktree for it with the issue note.

**Issue modal**: The Jam Board popup that shows one issue of the Issues tab. Its title is the issue's number and title, and its text is the issue's body.

**Help page**: The Jam Board popup that lists every key and what it does, grouped by where the key works.

**Filter**: The query typed after `/` in the Worktrees pane or a tab of pane 3 of Jam Board. It keeps only the lines that match it. Each tab of pane 3 keeps its own filter.

**Active filter**: The Worktrees pane toggle of Jam Board, on the `a` key, that keeps only the worktrees with an agentic session. The pane title reads `active` while it is on.

**Terminal filter**: The Worktrees pane toggle of Jam Board, on the `w` key, that keeps only the worktrees with a Rex session. The pane title reads `terminal` while it is on.

**Action mark**: The orange `▲` right of the PR number on a row of Jam Board that needs action. On my PR, someone else reviewed or commented. On a PR I review, the author pushed commits or someone commented.

**Submit mark**: The magenta `▲` right of the PR number on a row of Jam Board whose review has a comment to post. Posting the comment clears it.

**New PR mark**: The orange `▲` right of a repo's PR count in the Repos pane, and right of the PR number in the PRs tab, for a PR opened by someone else since the last dismissal. Jam Board's server finds new PRs by polling GitHub.

**Checkout mark**: The cyan spinner right of the PR number in the PRs tab while Jam Board checks out the PR. It takes the place of the new PR mark.

**Rex mark**: The green `▶` on a row of Jam Board whose worktree has a Rex session.

**Agent mark**: The dots on a row of Jam Board, one per agentic session in its worktree up to four, read from the agent state files. Blocked is a filled orange circle, done a filled green circle, working a blinking open green circle and idle an open green circle.

**Agent state file**: The file a harness hook writes per agentic session in `{worktree}/.jam-factory/agents/`.

**PR status**: The `Status` column of a row of Jam Board: `draft`, `approved`, `review requested`, `to review` or `merged`.
**Rex template**: A shared JSON file that defines a new Rex session's terminal layout, commands and initial focus. Several main checkouts can reference the same file, and every terminal starts in the selected worktree.

**Own-PR watch**: The server's record of my open PR in a linked worktree. It notes reviews and comments by other people since my last dismissal.
