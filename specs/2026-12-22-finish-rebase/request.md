# Request: session-20261222-1742-0a7cf72

- source: description

/jam:resolve-conflicts is used when resolving conflicts during a rebase. When called, the command should resolve the current conflicts and keep rebasing until the end.

## Assumptions

- Merge and cherry-pick keep the old wrap-up: show the staged diff and leave the commit to the user.
- During a rebase, the command runs `GIT_EDITOR=true git rebase --continue`, which keeps each replayed commit's message.
- On a rebase stop that is not a conflict, such as an `edit` step or an empty commit, the command asks the user. It never skips or aborts without approval.
- The Codex, Antigravity and Gemini copies and the README table get the same change.
