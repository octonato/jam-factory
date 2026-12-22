# Request: session-20261222-1836-3ab77e9

- source: description

`o` in PR pane opens in github, but on worktree it opens in jam board. this is confusing
we will change it
`o` will always open on github
`cmd+o` the jam board page

## Assumptions

- The rule covers every line of Jam Board, not only worktrees. `⌘o` opens the PRs page on a main line and the PR page on a PR.
- `⌘o` does nothing on an issue, because the Jam Board page has no issue page.
- `o` on a worktree whose branch has no PR shows the error of `gh`, as `⌘o` did before.
- The footer shows `github: o` on a worktree. Only the help page and the README list `⌘o`.
