# Deferred: session-20261205-0812-07f7df6

### E1: The README leaves out the automatic refresh
- round: 1 (F5)
- location: README.md:217
- issue: none

The new home page paragraph names only the refresh button. It does not say that the tiles refresh every 5 minutes, one repo at a time, while the home page shows.

**Suggested fix:** Add one sentence: while the home page shows, Jam Board refreshes the GitHub data of each repo every 5 minutes, one repo at a time.

### E2: The refresh throttle works per page, not per server
- round: 1 (Q1)
- location: app/core/dashboard/dashboard.html:1947
- issue: none

Each page runs its own scheduler. The app window and a browser tab on `#/` each refresh every repo every 5 minutes, so two refreshes can overlap. Does "at most one refresh at a time" mean per page or per server?

**Suggested fix:** If per server: serve the cached reply when it is younger than 5 minutes unless the request is forced, and guard the fetch with a mutex.

### E3: A hung refresh stops all scheduled refreshes
- round: 1 (Q2)
- location: app/core/dashboard/dashboard.html:1947
- issue: none

Nothing times out a refresh. A hung `gh` call keeps `refreshing: true`, and `nextDueRepo` returns null for every repo until the page reloads.

**Suggested fix:** Put a timeout on the fetch, for example with an `AbortController`.

### E4: Due time compares the server clock with the page clock
- round: 1 (Q3)
- location: app/core/dashboard/dashboard.html:1954
- issue: none

`nextDueRepo` compares the server's `fetchedAt` with the page's `Date.now()`. If the page clock ran 5 minutes or more ahead, every tick would fetch the first repo again.

**Suggested fix:** Age a fresh reply by the page's receive time, and use `fetchedAt` only for the cached seed.

### E5: `View` keeps a single variant
- round: 1 (Q4)
- location: app/src-tauri/src/github_view.rs:47
- issue: none

`View` keeps one variant, `Worktree`, and `VIEWS` is `[View; 1]`. Does the enum stay only to keep the JS `view` parameter stable?

**Suggested fix:** Decide whether to drop the enum and the `view` parameter.
