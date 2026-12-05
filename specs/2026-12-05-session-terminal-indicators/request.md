# Request: session-20261205-0756-07f7df6

- source: description

in the PR page, on each PR line I want to see
- the name of the branch and the target, something like: `main` <- `feature-01`
  where `main` is the target and `feature-01` is the PR branch. Not that this is not the same as the worktree path
- I want to see an indication that when there is a ongoing terminal session. 
  I want the same indicators we are already using. Also the color code we use.
- I want an indication if there are factory sessions and if they are ongoing or 'done'. Now, for that we need a different icon. Maybe something representing a document. 
- change the Zed and IntelliJ icons. I want the real ones. Search on the internet for it, if you don't find ask me

The two new indicators can be placed next to the chip with 'DRAFT', 'REVIEWED', etc.
The should have the same size as the icons we have of the right side: Zed, IntelliJ, GitHub

## Assumptions

- The PR's branch is the local branch the board already uses: `{owner}/{branch}` for a PR from a fork. The target is GitHub's `baseRefName`, now part of the PR data.
- The branches sit on the second line of the row body, before the worktree marker: `main ← feature-01 · ● org/repo/folder`. The worktree card and the PR page card show them too, since they share the row body.
- The marks show only for a PR whose branch is checked out in a worktree, since terminals and sessions belong to a worktree.
- The worktree rows without a PR on the PRs page show the marks too.
- The terminal mark is an SVG version of `▣`, in the existing terminal state colors: red needs you, accent idle, grey busy. Its hover text names the state.
- The session mark is a document icon. Its color follows the existing session tones: green when every session is done, accent when one is ongoing, orange when one waits for you, red when one is blocked. Its hover text lists each session and its stage.
- The marks use the 1.1em size of the row icons.
- The Zed and IntelliJ logos are the official monochrome marks from Simple Icons (`zedindustries`, `intellijidea`), scaled to the 16-unit icon box.
- `GLOSSARY.md` defines the terminal mark and the session mark.
