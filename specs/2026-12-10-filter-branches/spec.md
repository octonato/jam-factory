# Spec: filter the Worktrees pane and the PRs modal

## Problem

The Worktrees pane and the PRs modal of `jam-board-tui` list every line. With many worktrees or PRs, I need many arrow presses to reach the one I want. odeck solves this with a `/` filter on its PR screen. The Jam Board TUI has no filter.

## Change

Add a filter to the Worktrees pane and to the PRs modal. It works like odeck's PR filter (`octodeck/tui/src/tui/filter.rs` and `handle_key_pr_filter` in `octodeck/tui/src/tui/app_keys.rs`).

### Modes

A filter has two modes:

- **Typing**: the keys edit the query. The list narrows on each key.
- **Applied**: the query stays and the list stays narrowed. The keys work as they do today, on the narrowed list.

### Keys

- `/` opens the filter in typing mode, with an empty query. It works in the Worktrees pane when it has the focus, and in the PRs modal. In the Repos pane it does nothing.
- `/` on an applied filter returns to typing mode with the current query.
- In typing mode:
  - Every printable character goes into the query. This includes keys that are actions elsewhere, such as `q`, `j`, `k`, `h`, `c`, `r`, `t`, `?`, `1` and `2`.
  - `Backspace` deletes the last character.
  - `↑` and `↓` move the selection.
  - `Enter` applies the filter. With a blank query, `Enter` removes the filter.
  - `Esc` removes the filter.
  - `Ctrl+C` quits, as everywhere.
- In applied mode, `Esc` removes the filter. Without a filter, `Esc` does what it does today: it dismisses the action mark of a worktree row, or closes the PRs modal.

### Matching

- The match is a case-insensitive substring test of the trimmed query. A blank query matches every line.
- A PR in the PRs modal matches when the query occurs in `#{number}`, in its title or in its author handle. So `212`, `#21` and `#212` all match PR 212.
- A worktree row in the Worktrees pane matches when the query occurs in:
  - its branch, as the Worktree column shows it,
  - `#{number}` of its PR,
  - its title, as the Title column shows it: the PR title, else the stats title,
  - its author, as the Author column shows it.
- In the Worktrees pane, a main line shows when at least one row of its repo matches. The filter applies on top of the hidden worktrees: a hidden row stays out unless `H` shows the hidden rows.

### Selection

- The selection follows the rules it follows today. It stays on its line while that line shows, else it moves to the line in its place. A list without lines has no selection.
- In the PRs modal, `c` and `r` act on the selected PR of the narrowed list.
- A new board keeps each filter and narrows the new lines with it.

### Lifetime

- The Worktrees pane filter stays when the focus moves to the Repos pane and back.
- The PRs modal filter belongs to the open modal. Closing the modal drops it. The modal opens without a filter.

### Drawing

- While a filter exists, in either mode, the last line inside the border of the pane or modal is the filter bar. It shows ` /{query}` in bold yellow. In typing mode, a `█` cursor follows the query.
- The filter bar shows also when no line matches. The pane then shows `No matching worktrees` above it, and the modal shows `No matching PRs`.
- While a filter exists, the PRs modal title shows `({shown}/{total})` in place of `({total})`.
- In typing mode, the footer lists only `enter apply` and `esc clear`.
- The footer key lists of a worktree row and of the PRs modal add `/ filter`. The main line list stays as it is.
- The help page:
  - The Board section adds `/`: `Filter the Worktrees pane`.
  - The PRs modal section adds `/`: `Filter the PRs`.
  - A new Filter section lists the typing mode keys: `enter` applies the filter, `esc` removes it, `backspace` deletes the last character, and `↑ ↓` move the selection. It also says that `esc` removes an applied filter.

### Glossary

Add **Filter** to the Jam Board TUI section of `GLOSSARY.md`: the query typed after `/` in the Worktrees pane or the PRs modal, which keeps only the lines that match it.

## How to check

- `just build` in `app/` passes: format check, clippy and every test.
- Unit tests in `app/tui/src/app.rs` show that:
  - `/` and typed text narrow the Worktrees pane by branch, PR number, title and author, and keep the main line of each matching repo.
  - Keys such as `q`, `j` and `h` go into the query in typing mode and fire no action.
  - `Enter` applies the filter, and the arrows and row keys then act on the narrowed rows.
  - `Esc` removes the filter in both modes, and a second `Esc` dismisses the action mark again.
  - `/` on an applied filter returns to typing mode with the query.
  - The PRs modal narrows by number, title and author, and `c` checks out the selected narrowed PR.
  - `Esc` in the PRs modal removes the filter first, then closes the modal. A reopened modal has no filter.
  - A new board keeps both filters.
- Render tests in `app/tui/src/ui.rs` show the filter bar with and without the cursor, the PRs modal count, the two no-match texts and the typing mode footer.

## Assumptions

- "PR description" means the PR title. The TUI's `Pr` model holds no PR body, and the request does not ask to fetch one.
- The Worktrees pane matches the Title and Author columns as they show. For a row without a PR, that is the stats title and my own handle.
- The Worktrees pane does not match the repo name of a main line. The request lists only the branch, PR number, title and author.
- The Repos pane gets no filter. The request names only the PRs and the Worktrees pane.
- `Esc` on an applied filter removes the filter before it dismisses an action mark or closes the modal, as odeck's PR screen does.
- Arrows also move the selection in typing mode, as in odeck.
- Matching uses Unicode lowercasing, since PR titles can hold non-ASCII text.
- In typing mode, a key held with ⌘ or Ctrl adds nothing to the query. `Ctrl+C` still quits.
- The main line footer list gets no `/ filter`. The Repos pane shows the same list, and `/` does nothing there.
