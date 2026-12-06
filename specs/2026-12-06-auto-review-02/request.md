# Request: session-20261206-0900-43fb45d

- source: description

# Refresh a PR branch

## Goal

Bring a worktree's PR branch up to the PR head, even after the author rebased or force-pushed. Today `/jam:review` runs `git pull --ff-only` and blocks after a rebase.

## Decisions

- It is a board function. No agent runs it.
- It fetches the PR head.
- When the local head is an ancestor of the PR head, it fast-forwards.
- After a rebase or a force push, it resets the branch to the PR head.
- It refuses when the worktree has uncommitted changes.
- It refuses when the branch has local commits that the PR head lacks. A reset would lose them.
- Spec 05 calls it before each review round.

## Open questions

- Where do I trigger it by hand: a button on the worktree card, a key, or both?
- Is `gh pr checkout {pr} --force` enough? It resets the branch to the PR head and handles cross-repo PRs. The refusals above would run before it.
- How does it tell local commits from a rebase? One option: compare against the upstream ref as it was before the fetch.
- Should the blocked reasons of `/jam:review` point to this function instead of `gh pr checkout {pr} --force`?
