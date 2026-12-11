NEEDS WORK

## Findings

1. **should-fix**: dialog text becomes unreadable on a light terminal theme. See `app/tui/src/ui.rs:657`, used from `ui.rs:649`.
   - **Rationale**: The change removed the black background from the dialogs, but `dialog_lines` still draws the question and the confirm line in `Color::White` (ANSI 15, bright white). That color now sits on the terminal's default background. On a light theme, the quit, delete, reset and new worktree dialogs show near-invisible text. Solarized Light maps color 15 to its background color, so the text disappears. The red warning line stays readable. Before the change, the block set `bg(Color::Black)`, so the white text was readable on any theme. The help page and the PRs modal already use the default text color.
   - **Evidence**: I added a probe test in a throwaway worktree at 8f15e46. It opens the quit dialog and checks `cell_of(&buffer, "Quit jam-board?")`. `assert_eq!((cell.fg, cell.bg), (Color::White, Color::Reset))` passed. The existing `assert_popup_frame` check at `ui.rs:1120` also confirms that the first cell of the dialog text has `bg == Reset`.
   - **Fix direction**: Drop `.fg(Color::White)` at `ui.rs:657`, so dialog text uses the default text color. That matches the "default background" requirement and the other popups. The statement's "every other line color stays" covers the pane lines, not the dialog text.

## Questions

- **Two blue lines while the PRs modal is open.** Focus stays on the Repos pane, so its selected line keeps a blue background under the modal. In a 140×32 buffer, the `Jam Factory` row stays blue below the modal (seen in the mutation output). Lazygit draws the panel behind a popup as inactive. The old code also reversed both lines, so this is not new. Should the pane behind the modal show the unfocused bold style instead?
- **The unfocused selection on a main line is invisible.** Main lines in the Worktrees pane are already cyan and bold (`ui.rs:344`). When the Worktrees pane loses focus with a main line selected, the bold highlight adds nothing. This follows the spec. Is that acceptable?
- **The footer is cut at common widths.** The default key list grew from 136 to 163 characters, plus the version. At 140 columns, `help: ?` and `quit: q` fall off. `the_footer_shows_the_keys_and_the_version` moved from 160 to 200 columns to fit. This follows the requested format. Is the loss at narrow widths acceptable?

## Verification

- **Target**: `aeadef3..8f15e46`, 4 commits, reviewed at `8f15e461cb0fc1dbd1985c12e072c3edc2f5152c`. Only `app/tui/src/ui.rs` changed.
- **Where I ran**: a throwaway worktree at 8f15e46. `/tmp` was full, so the cargo target directory was a temporary folder under the git-ignored `app/target/`. I deleted it afterwards, and the checkout stays clean.
- **Tests**: `cargo +1.95.0 test --locked -p jam-board` passed: 239 + 2 tests, 0 failures.
- **Format and lint**: `cargo fmt -p jam-board -- --check` and `cargo clippy --locked -p jam-board --all-targets -- -D warnings` are both clean.
- **Mutations**, each run with `ui::tests`:
  - `draw_modal` passes `focused = false` (`ui.rs:634`). The tests caught it: `the_prs_modal_shows_the_prs_of_its_repo` failed.
  - The focused highlight becomes `bg(Blue).fg(White)` (`ui.rs:223`). The tests caught it: `the_selected_line_keeps_its_cell_colors` failed with `White != Cyan`.
- **Test integrity**: No assertion was removed. Two tests changed:
  - The footer test went from 160 to 200 columns because the key list is longer.
  - `lines_with("Worktree")[0]` became `line_with("Author")` because the new `[1]-Worktrees` title contains "Worktree".

  Both changes are justified. The new tests cover each requirement: rounded green focused frames, default unfocused frames, popup frames on the default background, blue selection that keeps the cell colors, bold unfocused selection, the blue footer, cyan help keys, the yellow PR number, the green version and the magenta `merged` status.
- **Scope and rules**: Every change belongs to the task. Under the root `AGENTS.md` glossary rule, no new domain term was added, so `GLOSSARY.md` needs no entry. The new comments describe the current behaviour.
