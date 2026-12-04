# Request: session-20261204-1404-3642fb7

- source: description

we recently changed how we delete a worktree. If we can't prove that the branch wasn't merger to main, we block the deletion. 

I want to change it. I want to be able to force it anyway. 
So the dialogue should offer a 'force' button and then we should just remove the branch using -D

## Clarifications

- Q: Should Force also pass `--force` to `git worktree remove`, which throws away modified and untracked files?
  A: No. Force skips only the merge check. A worktree with modified or untracked files is still refused.

## Assumptions

- The unmerged dialog reuses the modal's OK button, relabelled Force, next to Cancel. It adds no new button.
- `POST /api/worktrees/remove` takes `force=true` to skip the merge check. Without it, the server still replies 409 for an unmerged worktree, with the same text.
- A failed merge check still only tells the error. It does not offer Force.
