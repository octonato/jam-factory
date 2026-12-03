# Request: session-20261203-1224-de5614e

- source: description

If I delete a worktree from inside jam-board, the folder goes away, but it's not deleted from git. 
calling git branch gives:

* main
+ octonato/fix-not-linked-worktree
+ octonato/sandbox
  octonato/start-session-from-feedback

octonato/start-session-from-feedback dir is gone, but git still references the branch

## Clarifications

- Q: The user often squash-merges. Is that why `git branch -d` sees the branch as unmerged? A: Yes. The squash commit on `main` is not a descendant of the branch's commits.
- Q: How should Jam Board delete the branch of a removed worktree? A: Delete it when git sees it merged, or when `main` holds an equivalent squashed patch. Keep a local branch that is not merged into `main`.
- Q: How should removal treat a branch checked out for review, one the user did not author? A: Always delete it, with `git branch -D`. Local tweaks are dropped. Superseded by the next answer.
- Q: Which rule marks a review branch? A: None. Telling branches apart is too fragile. When Jam Board detects that the branch is merged or squash-merged into main, it removes the worktree and deletes the branch. Otherwise it removes neither the branch nor the folder. The popup warns that the branch is not merged yet and cannot be deleted, and offers no delete option. The user deletes such a branch by hand, outside Jam Board.

## Assumptions

- "Merged into main" means the main checkout's HEAD or its upstream holds the branch, as an ancestor or as one squashed patch (`commit-tree` of the branch's tree on the fork point, then `git cherry`).
- A branch that changes no file since its fork point is not squash-merged, so Jam Board keeps it unless it is an ancestor.
- A detached worktree follows the same rule, with its HEAD commit in place of the branch.
- A new `GET /api/worktrees/merged?path=<worktree>` route lets the board warn before it asks. `POST /api/worktrees/remove` checks again and replies 409 with the warning.
- A merged branch is deleted with `git branch -D`. A failed delete is now reported as a 500 error instead of being ignored.
