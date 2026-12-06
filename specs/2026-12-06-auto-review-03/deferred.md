# Deferred: session-20261206-1554-11ac6c4

### E1: The README and the glossary say every live review session gets a watch
- round: 1 (F5)
- location: README.md:260
- issue: none

README.md:260 says "Any live review session watches its PR". GLOSSARY.md:68 defines a Watch as "the server's record of a PR with a live review session". `register` watches only sessions on a linked worktree of a configured main checkout. A review on a main checkout gets no watch. An archived session also keeps its watch.

**Suggested fix:** In the README, write "A live review session on a linked worktree watches its PR". In the glossary, define a Watch as the server's record of a PR reviewed in a review session on a linked worktree.

### E2: Dismiss can hide a head the user never saw
- round: 1 (F7)
- location: app/core/src/server/watch.rs:133
- issue: none

`dismiss` stores the server's current head, not the head the user saw. A poll can record head C in the 2 s between the dashboard's last load and the user's `x` on the dot for B. Then C is dismissed, and its dot never shows.

**Suggested fix:** Send the notification's `head` in the dismiss POST, and store that head as `dismissed`.

### E3: A watched PR outside the first 100 open PRs never notifies
- round: 1 (F9)
- location: app/core/src/server/watch.rs:247
- issue: none

`poll_main` finds heads in `gh pr list --limit 100`. For a PR outside that list, `is_closed` runs `gh pr view --json state` on every poll and drops the head. The dot never shows for that PR.

**Suggested fix:** Ask `gh pr view` for `state,headRefOid`. Store the head when the state is `OPEN`. This costs no extra call.

### E4: No test covers the watch loop
- round: 1 (F10)
- location: app/core/src/server/watch.rs:332
- issue: none

No test runs `run`: the 5 s scan, the poll after a new watch, the 5-minute poll and the stop flag. Dropping `added ||` at watch.rs:341 passes every test.

**Suggested fix:** Extract one loop step with an injected clock. Test the poll after a new watch, the 5-minute poll and the stop flag.

### E5: Is `head != local` the intended rule?
- round: 1 (Q1)
- location: app/core/src/server/watch.rs:115
- issue: none

Should the dot show only when the PR head moved past the worktree's HEAD, as README.md:260 and GLOSSARY.md:70 say? T6 implements the "moved past" reading.

**Suggested fix:** none.

### E6: Should the `run` loop get a test?
- round: 1 (Q2)
- location: app/core/src/server/watch.rs:332
- issue: none

No test covers the `run` loop: the 5 s scan, the poll after a new watch, and the stop flag. E4 holds the same gap as a nit.

**Suggested fix:** none.

### E7: Should a watch stay ended after its PR is merged or closed?
- round: 1 (Q3)
- location: app/core/src/server/watch.rs:185
- issue: none

While the review session is still live, should the watch stay ended, or should the merge archive the review session? T8 keeps the watch ended.

**Suggested fix:** none.

### E8: Should the old PR's watch end when its worktree checks out another PR?
- round: 1 (Q4)
- location: app/core/src/server/watch.rs:132
- issue: none

T7 keeps the old watch but silences it while the worktree holds another branch.

**Suggested fix:** none.

### E9: Should archiving a review session end its watch?
- round: 1 (Q5)
- location: README.md:260
- issue: none

Today the watch lasts until the PR ends or the worktree is removed. The spec says archiving does not end it.

**Suggested fix:** none.
