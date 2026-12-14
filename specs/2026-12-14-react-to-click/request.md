# Request: session-20261214-1945-0c876f3

- source: description

clicking on a worktree or main branch should select it
double clicking, should execute the action as hitting 'Enter'

clicking on a pane that is not the selected one, should also selected it

## Assumptions

- A double click is two left clicks on the same line within 400 ms.
- Clicks do nothing while the help page, a dialog, the PRs modal or a filter in typing mode is open.
- A click on a pane border, header or blank area only focuses the pane.
- The mouse capture stops terminal text selection in the TUI.
