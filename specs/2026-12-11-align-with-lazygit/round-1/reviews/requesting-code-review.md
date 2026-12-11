## Review: aeadef3..8f15e46 (4 commits, `app/tui/src/ui.rs` only)

I reviewed the whole diff, the full file at HEAD and the history of each commit, and ran the gates. Gates: `cargo test -p jam-board` gives 241 passed. `cargo clippy --all-targets -- -D warnings` is clean, and so is `cargo fmt --check`. I ran them with `RUSTUP_TOOLCHAIN=1.95.0` and the existing ignored `app/target`, because `/tmp` is full.

### Strengths
- `frame_block` (`app/tui/src/ui.rs:316`) is the one place that builds a bordered block. It sets rounded corners and the border style. A grep finds no other `Block::bordered()`, so every frame meets the rounded-corner rule.
- The selection highlight is a patch: `bg(Blue)` when focused, `BOLD` when not (ui.rs:222). Each cell keeps its fg, and `the_selected_line_keeps_its_cell_colors` proves it (Cyan fg on Blue bg, not reversed, not bold).
- Removing `.filter(|_| focused)` is enough to give the unfocused pane its bold selection. The unfocused pane also keeps its selected row in view now.
- The tests check cell attributes (fg, bg, modifier, symbol), not only text. `assert_popup_frame` checks the cell inside the corner, so a restored `bg(Black)` on any popup fails the test.
- The new title `[1]-Worktrees` contains "Worktree". The author saw this and moved two alignment tests to the "Author" header line, so `lines_with(.., "Worktree")[0]` no longer picks the title.
- Every item in the plan is present: titles, focused and unfocused styles, rounded frames, blue and bold selection, the `label: key | …` footer in blue, green popup borders on the default bg, cyan help keys, bold default-color section titles, yellow PR number, green version, magenta `merged`.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)
1. **Dialog text is bright white on the terminal's default background** (`app/tui/src/ui.rs:657`, with `ui.rs:649`).
   - **What's wrong:** `dialog_lines` draws every question and confirm line in `Color::White` + bold. ratatui's `White` is SGR 97, bright white. The diff removed the dialog block's `bg(Color::Black)`, and that background was what made this text readable.
   - **Scenario:** Use a light terminal theme, for example Solarized Light, where SGR 97 is the background color. Press `d` on a worktree. " Delete the worktree jb-tui? " and " Confirm (y), Cancel (n/Esc) " are invisible, so the user cannot read which branch the destructive action targets. The reset dialog's SHA line and the new-worktree name input hit the same problem. Only the red warning line stays readable.
   - **Siblings:** All other popup text in the diff uses the default fg. Help descriptions are `Span::raw`. Help section titles were changed to bold in the default fg. The dialog is the odd one out.
   - **Fix:** `let text = Style::new().add_modifier(Modifier::BOLD);`
   - **Spec note:** the spec's "every other line color stays" can be read as keeping White. Please confirm the intent.

#### Minor (Nice to Have)
2. **Commit d36c63f's message describes changes that are not in it.** It lists the blue selection, the `label: key` footer and the yellow PR number. Those land in 583a388, b917c95 and 8f15e46; d36c63f still draws REVERSED and the old footer. Anyone who reads or bisects onto d36c63f is misled. If the range is squashed under this message, it becomes correct.

### Recommendations
- `title_style` and `border_style` (ui.rs:299, ui.rs:307) now have the same body. One function would keep them from drifting apart. This is a preference, not a finding.
- Plan-level question 1, footer width:
  - The `label: key | ` format makes the worktree key list 27 columns wider: 136 to 163 characters.
  - With the leading space and a dev version (" vX.Y.Z-xxxxxxxx ", 17 columns), the footer needs 181 columns. A tagged build needs 172. It used to need 154 and 145.
  - At 160 columns, where the old footer fit, the new one cuts off `help: ?` and `quit: q`. The test at ui.rs:1655 went from 160 to 200 columns to absorb this.
  - The user runs lazygit next to the board, so a narrow terminal is likely. Is losing the last keys acceptable, or should the list shrink, as lazygit's footer does?
- Plan-level question 2, unfocused main line:
  - A main line's only non-empty cell is already Cyan + bold (ui.rs:342). When a main line is selected in the unfocused Worktrees pane, the bold highlight adds nothing visible.
  - To reproduce: press ↑ onto `octonato/jam-factory`, then press `2`. The Worktrees pane shows no selection.
  - This is no worse than before, when the unfocused pane showed no selection at all. Should the spec accept this?

### Declined to judge
- Contrast of LightBlue authors, DarkGray hidden rows and Cyan branches on the Blue selection bar: the spec requires that cells keep their text colors.
- Readability of the blue footer on themes where ANSI blue is dark: the spec requires blue.
- The title padding: the title renders as `╭ [1]-Worktrees ─`, and I believe lazygit draws `╭─[1]-Status─`. The spaces come from `format!(" {} ", ...)`, which predates the change, and the spec fixes only the title text.
- The selection bar does not cover the pane's 1-column horizontal padding: the spec is silent, and this is a fine point of lazygit likeness.
- The focused pane keeps its blue bar under and around an open PRs modal: this predates the change (it was reversed before), and the spec is silent.
- The unfocused pane now scrolls to keep its selected row in view instead of resetting to the top: this follows from the spec's bold selection and helps the user.
- `the_help_shows_cyan_keys_under_bold_section_titles` finds the key by its first occurrence on the whole screen line, so pane text to the left of the popup could match. It is fragile, but it passes and names no failure.
- No direct test checks that the PR number is yellow in the PRs modal: `pr_cells` and the tested worktree line share `number()`.
- The dialog border changed from yellow to green: the spec requires it.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The change does what the plan asks, with clean helpers, tests at the cell level and green gates. The one real regression is the bright-white dialog text, which loses its guaranteed contrast now that the black background is gone. The fix is one line.
