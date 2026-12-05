# Spec: start a review from the worktree page

## Problem

To review a worktree's PR, the user opens a Claude tab on the worktree page and types `/jam:review` by hand. Jam Board should start the review with one key or one click.

## Change

### Where it is available

- The key and the button exist only on a linked worktree whose branch has an open PR. The worktree card then shows the PR row (`worktreePrHtml` in `app/core/dashboard/dashboard.html`), and the worktree has an entry in `worktreePrs`.
- The main checkout never gets them.
- A linked worktree with no open PR on its branch gets neither the key nor the button. The key does nothing there.
- While the PR list has not loaded, the worktree has no open PR as far as the board knows.

### The `r` key

- `r` on the worktree page starts a review. This covers the Terminal item, the GitHub item and each session item of the worktree page, as `t` and `g` do today.
- On a session item, the board first asks to discard unsaved editor changes, as `t` does (`confirmDiscard`).

### The Review button

- The worktree card's actions get a Review button when the card shows the open PR. It does what `r` does.
- Its title is `Start a review (r)`.

### What starting a review does

1. Jam Board goes to the worktree's Terminal item when another bar item shows.
2. It opens a new tab, even when a review tab is already open. Earlier tabs stay open.
3. It selects and shows the new tab.

The tab runs Claude with the prompt `/jam:review` in the worktree folder:

- The server gets a new terminal program, `review`, next to `shell`, `claude` and `lazygit` (`program_for` in `app/core/src/server/terminal.rs`).
- `review` runs `$SHELL -l -i -c 'claude "/jam:review"'`: the `claude` program's login shell, with the command `claude "/jam:review"`. It passes no mode flag.
- It runs through `terminalWrapper`, as every terminal does (`wrapped`).
- `/api/terminals` lists the tab with `program: "review"`. A Claude tab that `r` opens on the PRs page stays a separate `claude` tab.

### Tab names

- A review tab is named `review`, `review 2`, `review 3`, and so on.
- The name is the first one in that sequence that no open tab of the worktree holds. For example, with `review` and `review 2` open, the next tab is `review 3`. After the user closes `review`, the next tab is `review` again.

### Help and docs

- The shortcuts help lists `r`, "Start a review in a new tab", in the **Worktree page** and **Session item** sections.
- `README.md` says how to start a review from the worktree page, which tab it opens and that it needs an open PR. It lists the review tab's command next to the shell, Claude and lazygit commands in the `terminalWrapper` paragraph.

## How to check

- `just test` and `just check` in `app/` pass.
- Rust tests: `program_for` maps `review` to the login shell with `-l -i -c 'claude "/jam:review"'`, and runs it through a wrapper.
- Dashboard tests:
  - `r` on the worktree page of a worktree with an open PR opens a socket on `/api/terminal?…&program=review&name=review…` and selects the new tab.
  - A second `r` opens `review 2`. Closing `review`, then `r`, opens `review`.
  - `r` from a session item or the GitHub item goes to the Terminal item and opens the tab.
  - The card shows the Review button only with an open PR, and a click opens the tab.
  - With no open PR, or on the main checkout, `r` opens no tab and the card has no Review button.
  - The shortcuts dialog lists `r` in both sections.

## Assumptions

- "Count the open tabs" means the first free name in the sequence. A plain count could give a name an open tab already holds.
- The Review button is an icon button, like the other worktree card actions, placed first. Its icon follows the board's 16×16 stroke style.
- `r` works on every bar item of the worktree page, as the other worktree keys do, so the help lists it in both sections.
- `r` without an open PR does nothing and shows no message, as `d` does on a page with no linked worktree.
- No new glossary term. A review tab is a terminal tab, and the Review button is a worktree card action.
