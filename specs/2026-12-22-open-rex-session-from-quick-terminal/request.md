# Request: session-20261212-0812-38d041a

- source: description

In Rex, we have a quick terminal that stays apart from the main terminal window.
 
If I create or try to navigate to a worktree from there, nothing happens. 
Creation works, but it doesn't switch to the terminal in the main window.

If I hit Enter on an existing worktree, it doesn't switch either. 
We are missing integration between the quick terminal and the main terminal window

## Clarifications

- The Rex app applies `session.select` to the window in front. With the quick terminal in front, the main window never switches. Hiding the quick terminal with `client.quick_terminal.toggle` first, then calling `session.select`, switches the main window. Tested by hand.
- The quick terminal runs in its own Rex session, labelled `quick-terminal`.
- Showing the quick terminal again after the switch works, but it flickers.
- Calling `session.select` with `-s` or `-b` pointing at the target session does not switch the main window either. The Rex app offers no way to switch the main window while the quick terminal stays open.
- The user chose: when the TUI runs in the quick terminal, hide the quick terminal, then switch the main window. The quick terminal stays closed.
- Creating a worktree in the TUI opened no Rex session before, from any window. The user chose: after the server creates the worktree, the TUI opens its Rex session, as Enter does.
- After trying option 2, the user switched to option 1: hide the quick terminal, switch the main window, then show the quick terminal again. A `jam-board --hide-quick-terminal` flag keeps it hidden. The flag is a command-line argument, not a `config.json` field.
