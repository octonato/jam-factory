# Deferred: session-20261207-1914-b5e29e1

### E1: A tile bell can count a notification that no row shows and nobody can dismiss
- round: 1 (F3)
- location: app/core/dashboard/dashboard.html:2122
- issue: none

`repoNotificationCount` counts every notification of the repo, including those of temp worktrees, which the board now hides. The repo tile then shows the bell, but no PR row or worktree row carries it. The temp worktree page has no card, and `worktreeKey` returns false for an unlisted path (dashboard.html:6429), so `x` cannot dismiss it.

**Suggested fix:** Skip notifications whose `worktree` passes `isTempWorktree`, or settle it with the same rule as F1.

### E2: The README still describes the red dot
- round: 1 (F5)
- location: README.md:260
- issue: none

README.md:260 still says "a red dot shows on the repo tile, the PR row and the worktree card". It also says "click the dot button on the worktree card". The change replaces the dot with the reviewed chip and the orange bell. README.md:202 says the pop-up lists each checkout "with its linked worktrees", but temp worktrees no longer show.

**Suggested fix:** Rewrite README.md:260 around the reviewed chip and the bell. Say at README.md:202 that worktrees in temp folders do not show.

### E3: Should the `to review` chip stay next to the bell mark?
- round: 1 (Q1)
- location: app/core/dashboard/dashboard.html:3055
- issue: none

A PR with a notification, no board review and a pending review request loses its `to review` chip while the bell mark shows. Before the change, both the chip and the red dot showed.

**Suggested fix:** In the not-reviewed branch of `prChips`, push the bell mark and also the `to review` chip, if wanted.

### E4: The worktree card shows two bells
- round: 1 (Q2)
- location: app/core/dashboard/dashboard.html:2410
- issue: none

While its worktree has a notification, the worktree card shows one bell in the chips and one on the dismiss button. Is the duplicate bell wanted?

**Suggested fix:** Decide whether the card's chips should skip the bell mark when the dismiss button shows.

### E5: Where should the board hide temp worktrees?
- round: 1 (Q3)
- location: app/core/dashboard/dashboard.html:1881
- issue: none

The board hides temp worktrees only on the client. Options: hide them on the server too, keep them in `reposState` for lookups and filter only at the display sites, or refuse the checkout with a message. Triage picked the message for F1. The broader rule stays open.

**Suggested fix:** Pick one rule and apply it to lookups, rows, counts and notifications.
