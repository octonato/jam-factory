# Request: session-20261210-2003-646ef77

- source: description

review requested should only show if it was explicitly asked to my github user

## Assumptions

- "My GitHub user" is the `githubUser` of `~/.jam-factory/config.json`, the same user the watcher uses.
- Without a `githubUser`, no PR shows `review requested`.
- Team review requests never count, even when the user belongs to the team.
- The login match ignores ASCII case.
- The change sits in the server's `reviewRequested` flag, so the TUI status and the dashboard `to review` chip both follow it.
