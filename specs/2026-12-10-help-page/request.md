# Request: session-20261210-1807-a09016b

- source: description

build a help page like in odeck
Opens with ?, dismiss with Esc

## Assumptions

- The help page belongs to `jam-board-tui`. The desktop Jam Board already has a `?` list.
- It follows odeck's keybindings popup: a centered bordered list that scrolls with `↑ ↓ k j` when the screen is short.
- It groups the keys by where they work: Board, Worktree row, Main line and PRs modal. odeck sorts one flat list with a scope column.
- `?` opens it on the board and over the PRs modal. It does not open over a confirm dialog.
- Only `Esc` closes it. `Ctrl+C` still quits. Every other key does nothing while it is open.
- Each footer key list gains `? help`. While the help page is open, the footer shows `↑↓ scroll  esc close`.
- The README and `GLOSSARY.md` gain a short entry for the help page.
