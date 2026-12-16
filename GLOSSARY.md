# Glossary

The terms of Jam Board, Jam Board Desktop and the workflow around them. An alias in parentheses names the same thing.

## Workflow

**Main checkout**: A repository clone listed in `repos` in `~/.jam-factory/config.json`, at its `location`. Jam Board and Jam Board Desktop list it with its linked worktrees.

**Worktree**: A linked git worktree of a main checkout, in a sibling folder. It holds one feature branch.

**Session**: One run of the factory on one branch. Jam Board Desktop shows its stages and files.

**Session type**: What a session does. Its `flow` in `session.json` sets it:

- **Build**: `/jam:take` takes one change through spec, plan, implement, verify and triage.
- **Vibe**: `/jam:just-vibe` runs a quick task with no spec, plan or review. `/jam:review --fix` and `/jam:feedback` also start one for the work already on a branch that has no live session.
- **Review**: `/jam:review` reviews a coworker's PR and writes a PR comment. It starts a review session on a branch with no live session, or for the PR you name.
- **Walk**: `/jam:walk-through` explains a code path or a change, one step at a time.

**Live session**: A session that is not archived. A branch holds at most one live build or vibe session and one live review session.

**Archived session**: A session with `archived: true`. Jam Board Desktop hides it. Archive a session to start a new one of its type on the same branch. Commit and archive also commits the session's Markdown files to the repo's spec folder.

**Spec folder**: The folder of a repo, set by `specDir` in its `repos` entry, that receives the Markdown files of its committed sessions.

**PR setting**: The choice, set by `prEnabled` in a repo's `repos` entry, of how its branches reach the base. With `true`, the default, a branch goes through a PR. With `false`, `/jam:finalize-session` squash-merges it into the base.

**Deferred walk**: The step of `/jam:finalize-session` that goes through the session's deferred findings, one by one. For each one, I decide to fix it, dismiss it, keep it or open an issue for it. A kept finding is marked reviewed, and later walks skip it.

## Journal

**Agent journal**: The daily Markdown file of an org that holds one journal block per build, vibe or review session. It lives at `{root}/{org}/_journal/{YYYY-MM}/{YYYY-MM-DD}-{org}-agent.md`.

**Dev journal**: The daily Markdown file of an org that holds short lines linking to the sessions' journal blocks. A review round gets its own line, and every other session one line per day. It sits next to the agent journal of the same day, as `{YYYY-MM-DD}-{org}-dev.md`.

**Journal block**: The section of the agent journal that records one session: its request, a summary of the discussions, its deferred findings and its GitHub links. It stays in the agent journal of the day the session started.

**Continuation stub**: A one-line block in a later day's agent journal that links back to a session's journal block. The factory adds it, once per day, when the session writes to its journal on a later day.

## Jam Board Desktop

**Jam Board Desktop** (board GUI, board desktop): The desktop app `Jam Board Desktop.app`, run by the binary `jam-board-desktop`. It shows sessions, worktrees, PRs and GitHub pages. `jam-factory-server` serves its pages. A `jam-board://` link that starts it opens only the linked worktree's window. A click on its Dock icon opens the main window when no window shows.

**Home page** (main page): The page at the root of Jam Board Desktop. It shows one repo tile per main checkout, grouped by org under a title. Orgs come in alphabetical order, tiles in config order.

**Repo tile**: The card of one main checkout on the home page. It shows the repo's name, version and counts, and opens its PRs page. The name is the config `name`, else the GitHub name.

**PRs page**: The page of one main checkout. It lists its open PRs and its worktrees without a PR.

**Terminal mark**: The icon on a PRs page row whose worktree has terminal tabs, and on each repo tile. It takes the color of the most urgent terminal state.

**Session mark**: The document icon on a PRs page row whose worktree has live sessions, and on each repo tile. Its color shows whether the sessions are done, ongoing, blocked or waiting for you.

**PR page**: The page of one open PR that no worktree holds. It shows the PR's card and its GitHub item, and checks the PR out.

**Worktree page**: The page of one worktree. It shows the worktree card, the bar and the selected bar item. It opens on its first session item, or on an empty page when the bar has no item.

**Worktree card**: The top of the worktree page. It shows the worktree, or its PR as the PRs page shows it, and the worktree's actions.

**Bar**: The row under the worktree card. It holds one item per live session, and the GitHub item and the Terminal item when they show.

**GitHub item**: The bar item that shows the worktree's PR, its issue or its repo page in a GitHub view. It shows once ⌘G or ⌘-click on the worktree card's GitHub icon opens it, until the window closes.

**Terminal item**: The bar item that shows the worktree's terminal tabs. It shows while the worktree has a terminal tab.

**Terminal wrapper**: The command, set by `terminalWrapper` in `~/.jam-factory/config.json`, that runs every Jam Board Desktop terminal. An example is a script that runs the terminal in a VM.

**Sidebar**: The left column of the worktree page while a session item is selected. It holds the session strip and the session timeline.

**Session strip**: The facts of the selected session, as pills, and its archive button.

**Session timeline**: The nodes of the selected session, top to bottom, with a label before each round.

**Node**: One point on the session timeline, such as `spec`, `review` or `triage`. Its state shows whether it is done, running, waiting for you, blocked or next. Click it to open its file in the viewer.

**Viewer**: The pane right of the sidebar. It shows the file of the selected node.

**Submit**: The Jam Board Desktop action that posts a review round's PR comment on GitHub as a comment review. It records the post in `round-N/submitted.md`.

**Follow-up question**: A question in a review round's comment about a finding of the last posted round that the PR author neither addressed nor answered. The factory asks it once.

**Branch refresh**: The Jam Board Desktop action that brings a worktree's PR branch to the PR head. It fast-forwards the branch, or resets it after a rebase or a force push. It refuses when it would lose uncommitted changes or local commits.

**Watch**: The server's record of a PR being reviewed in a linked worktree, including its submitted reviews and acknowledged commit and comment activity. Submitted reviews still count after their sessions are archived. The watch ends when the PR is merged or closed, or its worktree is removed.

**Reviewed chip**: The chip on a PR row and a worktree card when a Jam Board Desktop review of the PR posted its comment from the PR's worktree, including an archived review. It turns orange with a bell when new commits or comments need attention. Dismissing the bell acknowledges the activity.

**Notification bell**: The orange bell that marks new commits or comments on a PR you review. It shows in the reviewed chip, on a PR row without one, on the dismiss button of the worktree card, and on a repo tile for any of its PRs.

**GitHub view** (GitHub page): A GitHub page shown inside Jam Board Desktop, on a GitHub item or a PR page.

**Go menu** (navigation menu): The app menu that holds the board-wide keys. They work on every page, even while a GitHub view has the focus:

- **Branches** (⇧⌘B), **Worktrees** (⇧⌘W) and **Terminals** (⇧⌘T) open the jump pop-up on that tab.
- **GitHub** (⇧⌘G) opens the GitHub pop-up.
- **Previous Bar Item** (⌥⌘[) and **Next Bar Item** (⌥⌘]) select the bar item left or right of the current one, and wrap around at the ends.
- **Terminal Item** (⌘T) selects the Terminal item. On the Terminal item, or when it has no tab, it opens a shell in a new tab.
- **GitHub Item** (⌘G) opens and selects the GitHub item.
- **First Session Item** (⌘S) selects the first session item. It does nothing when the bar has no session item.
- **Open in New Window** (⌘N) opens the shown bar item of a worktree page in its own window.
- **Jam Board Window** (⌘0) opens the main Jam Board Desktop window from a worktree's own window.

**Jump pop-up**: The pop-up of ⇧⌘B, ⇧⌘W and ⇧⌘T. Its Branches, Worktrees and Terminals tabs list the pages to jump to.

**GitHub pop-up**: The pop-up of ⇧⌘G over a GitHub view. It checks out a PR, starts work on an issue or loads a repo page.

## Jam Board

**Jam Board** (board): The terminal app `jam-board`. It shows my worktrees and the PRs I review, and opens them in my tools.

**Worktrees pane**: The top pane of Jam Board. It lists every linked worktree, mine and the ones that hold other people's PRs, under the main line of its repo.

**Repos pane**: The bottom left pane of Jam Board. It lists the main line of each repo, with its PR, worktree and Rex session counts and its version.

**Main line**: The line of a repo's main branch in a pane of Jam Board. In the Worktrees pane, it heads the rows of its repo. It lists its repo's PRs or issues in pane 3 and creates worktrees.

**Hidden worktree**: A worktree that Jam Board leaves out of the Worktrees pane. A main line whose rows are all hidden is left out too. `~/.jam-factory/tui-hidden.json` keeps the hidden worktrees.

**Pane 3**: The bottom right pane of Jam Board. It shows the repo selected in the Repos pane in two tabs, the PRs tab and the Issues tab. Its title names both tabs and highlights the active one.

**PRs tab**: The tab of pane 3 that lists the open PRs of the repo, without the PRs a worktree holds. It checks out a PR into a worktree and opens it in Rex, and can start a review there.

**Issues tab**: The tab of pane 3 that lists the 20 most recent open issues of the repo. It opens an issue in the issue modal or on GitHub, and creates a worktree for it with the issue note.

**Issue modal**: The Jam Board popup that shows one issue of the Issues tab. Its title is the issue's number and title, and its text is the issue's body.

**Help page**: The Jam Board popup that lists every key and what it does, grouped by where the key works.

**Filter**: The query typed after `/` in the Worktrees pane or a tab of pane 3 of Jam Board. It keeps only the lines that match it. Each tab of pane 3 keeps its own filter.

**Active filter**: The Worktrees pane toggle of Jam Board, on the `a` key, that keeps only the worktrees with an agentic session. The pane title reads `active` while it is on.

**Action mark**: The orange `▲` right of the PR number on a row of Jam Board that needs action. On my PR, someone else reviewed or commented. On a PR I review, the author pushed commits or someone commented.

**New PR mark**: The orange `▲` right of a repo's PR count in the Repos pane, and right of the PR number in the PRs tab, for a PR opened by someone else since the last dismissal. Jam Board's server finds new PRs by polling GitHub.

**Rex mark**: The green `▶` on a row of Jam Board whose worktree has a Rex session.

**Agent mark**: The dots on a row of Jam Board, one per agentic session in its worktree up to four, read from the agent state files. Blocked is a filled orange circle, done a filled green circle, working a blinking open green circle and idle an open green circle.

**Agent state file**: The file a harness hook writes per agentic session in `{worktree}/.jam-factory/agents/`.

**PR status**: The `Status` column of a row of Jam Board: `draft`, `approved`, `review requested`, `to review` or `merged`.
**Rex template**: A shared JSON file that defines a new Rex session's terminal layout, commands and initial focus. Several main checkouts can reference the same file, and every terminal starts in the selected worktree.

**Own-PR watch**: The server's record of my open PR in a linked worktree. It notes reviews and comments by other people since my last dismissal.
