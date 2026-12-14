# Request: session-20261214-1806-e2b7e0c

- source: description

When jam-board desktop is not running and I open a Worktree page from jam-board (tui), I always get the main jam-board desktop page + the jam-board worktree. 

This is not needed. As I work more often from the TUI, I have my dashboard already in front of me. I don't need the desktop jam-board. We don't need to remove it, but we can make it less proeminent. 

In addition to that, the main reason to open a board worktree page is to read the session, but it's now defaulting to the github tab. 
We will do the following:
- if there is nothing, show me an empty page
- if there is a jam session, select the first one
- github pane opens only if I cmd+click on the github icon or if I cmd+g (otherwise we don't even show the github tab)
- same for the Terminal, only show if there there is an open terminal. Otherwise hide the tab

## Clarifications

- Q: A worktree has a jam session and an open terminal tab. Which item does its page select on entry? A: The first session, except for actions that open a terminal (t, g, r, the Terminals jump tab, Cmd+T). They still land on the Terminal item.
- Q: Does the GitHub item stay in the bar after Cmd+click or Cmd+G opens it? A: Yes, until the window closes.

## Assumptions

- A `jam-board://` launch opens no main window. The app waits 500 ms for a link at launch, then opens the main window only when no window is open.
- A click on the Dock icon with no visible window opens or focuses the main window. ⌘0 still opens it from a worktree window.
- The empty page keeps the `+` button of the tab strip. It is the only mouse path to open a shell.
- The Terminals jump pop-up tab, `openWorktree` (g, t) and `startReview` (r) land on the Terminal item even when the worktree has sessions.
- A PR page whose PR gains a worktree in a browser lands on the first session item of that worktree.
- Previous and Next Bar Item go to the last and first item when no item is current.
- The desktop crate builds only on macOS. On Linux, clippy and its tests ran with the macOS-only `RunEvent` arms gated out for the check, then reverted.
