# Request: session-20261217-1747-3efd5ba

- source: description

remmove the archive options from the desktop and TUI

when we finalize a session, we don't need to archive the session. We keep it as done. 
We can remove the archive from the session.json. Make sure old session won't break

add a -m|--merge option to /jam:finalize-session 
iff prEnabled = false, this option skip the prompting asking for squash-merge into main

## Clarifications

- Q: Without archiving, what lets a new session start on a branch that has one? A: A `finalized` flag that `/jam:finalize-session` sets. Only a finalized session frees the build/vibe slot.
- Q: Which sessions does Jam Board show? A: All sessions, finalized ones included.
- Q: What happens to the spec commit? A: `commit_session` still commits the Markdown files to `specDir`. Jam Board loses both the Archive and the Commit and archive buttons.
- Q: Does "desktop and TUI" mean the Jam Board page? A: Yes.
- Q: What frees a review slot? A: Nothing. A review is per worktree; it keeps adding rounds, and the worktree is deleted when done.
- Q: How are old sessions with `archived: true` handled? A: The store migrates them on startup, rewriting `archived` to `finalized`.

## Assumptions

- The MCP tool `archive_session` becomes `finalize_session`. The `list_sessions` flag `include_archived` becomes `include_finalized`.
- `commit_session` only commits. `/jam:finalize-session` calls `finalize_session` after it.
- The board lists every session. Its session strip shows a `finalized` pill for a finalized session, and holds no button.
- `/jam:finalize-session` with any argument other than `-m` or `--merge` shows the usage and stops.
- `--merge` with `prEnabled` true or absent prints one line saying it does not apply, then goes on.
- `--merge` skips only the Merge prompt. The main checkout checks still ask when they fail.
- The dashboard JS tests were edited but not run: this machine has no `node`.
