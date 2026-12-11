# Request: session-20261209-1840-7af8289

- source: description

on start, it's too slow. The info should be already in the server. Check why it takes so long

## Assumptions

- "On start" means the start of `jam-board-tui`. Its first poll cycle listed every repo's PRs with `gh`, one repo after another, and ignored the server's PR cache.
- The first cycle now reads `/api/prs/cached`. It lists with `gh` only the repos whose cache is empty. The 5-minute listing schedule starts at the first good cycle.
