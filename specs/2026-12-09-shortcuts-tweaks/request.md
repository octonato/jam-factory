# Request: session-20261209-1917-10f2708

- source: description

some tweaks for the layout

- diff: use two columns for the add and removed. Alignt on the right. width is the largest one
- `d` to delete a worktree from the board, warn if not merged (warn only on own PRs)
- `Enter` opens it in Rex (remove the t). No need to add it to the foot bar
- cmd+Enter opens it on Jam Board Desktop. Remove the `j` binging
- j/k works like arrows, eg Lazygit
- `r` to review, open a session and start `claude /jam-review`. If there is a Rex session already, move to it and start a new block.
- `R` to refresh branch (see git.review.refresh below)


git.review.refresh is a function I have in my shell
git.review.refresh () {
        local BRANCH_NAME=$(git-current-branch)
        local UPSTREAM
        if ! UPSTREAM=$(git rev-parse --abbrev-ref @{upstream} 2>/dev/null)
        then
                echo "No upstream branch for $BRANCH_NAME"
                return 1
        fi
        git fetch --quiet || return 1
        local LOCAL_REV=$(git rev-parse --short HEAD)
        local REMOTE_REV=$(git rev-parse --short @{upstream})
        if [ "$LOCAL_REV" = "$REMOTE_REV" ] && [ -z "$(git status --porcelain)" ]
        then
                echo "Already up to date with $UPSTREAM"
                return 0
        fi
        echo "Reset $BRANCH_NAME to $UPSTREAM ($LOCAL_REV -> $REMOTE_REV)"
        echo "Uncommitted changes and local commits will be lost."
        echo -n "Continue? (y/N) "
        read -r confirm
        if [ "$confirm" != "y" ] && [ "$confirm" != "Y" ]
        then
                echo "Aborted."
                return 1
        fi
        git reset --hard @{upstream}
}

`R` should do the same. We can have a confirmation

## Clarifications

- Q: `r` lists the PRs at once today. Where does that go? A: `cmd+r`. The TUI never runs `gh`; the server does.
- Q: How does `d` confirm? A: Always show a dialog. My own unmerged rows add a warning. The delete must remove the folder and the worktree entry in the main checkout, so main shows no stray worktree.
- Q: Fallback for `cmd+Enter`? A: `b` also opens Jam Board Desktop.
- Q: Which review command? A: `claude /jam:review`.

## Assumptions

- The diff headers are `+` and `−`, right-aligned over their columns.
- `d` warns when the row is in My work and its stats do not say `merged`, including before the first stats read. Without the warning, the delete is not forced, so the server still refuses an unmerged worktree.
- `R` fetches first. It opens the reset dialog only when HEAD differs from the upstream or the worktree has changes. The reset goes to the fetched upstream sha, not to `@{upstream}` at reset time.
- `r` opens a new tab labelled `review` with `rex run`. A new session also gets its usual shell tab.
- The footer lists `b board`, `r review`, `R refresh`, `d delete` and `⌘r reload`. It lists neither `Enter` nor `cmd+Enter`.
- `cmd` keys need the kitty keyboard protocol. The TUI turns it on only when the terminal reports support.
