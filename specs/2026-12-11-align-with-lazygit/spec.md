# Spec: align the Jam Board TUI look with lazygit

## Problem

The Jam Board TUI uses fuchsia for its pane borders, titles, footer keys and help keys. The focused pane's title has a fuchsia background. Lazygit, which the user runs next to Jam Board, uses a different look. The two tools should look the same.

## Goal

Make the TUI chrome match lazygit's default theme. Keep the pane arrangement: Worktrees over Repos, at full width. Keep the colors of the worktree lines, except the PR number.

All changes are in `app/tui/src/ui.rs`.

## Changes

### Pane frames

- Every frame has rounded corners: the Worktrees pane, the Repos pane, the PRs modal, the help page and the dialogs.
- The focused pane has a green, bold border and a green, bold title. The title has no background.
- The unfocused pane has a border and a title in the terminal's default text color.
- The pane titles are `[1]-Worktrees` and `[2]-Repos`.

### Selected line

- In the focused pane and in the PRs modal, the selected line has a blue background. The text colors of its cells stay. It is neither reversed nor bold.
- In the unfocused pane, the selected line is bold, with no background. Today the unfocused pane shows no selection.

### Footer

- The key list uses lazygit's format: `label: key`, with the entries joined by ` | `. For example: `zed: z | intellij: i | lazygit: g`.
- The whole key list is blue.
- The error, the notice and the version keep their current look.

### Popups

- The PRs modal, the help page and the dialogs have a green, bold border. The PRs modal and the help page have a green, bold title, with no background.
- The dialogs no longer have a yellow border.
- Popups have no black background. They use the terminal's default background.
- On the help page, the keys are cyan. The section titles are bold, in the default text color.

### Line colors

- The PR number is yellow, in the worktree lines and in the PRs modal.
- The version in the Repos pane is green.
- Every other line color stays as it is, including the fuchsia `merged` status.
- The filter bar stays yellow.

## Out of scope

- Moving the panes into lazygit's arrangement, with a left column and a main view.
- Reading a custom lazygit theme from the user's config.
- The Jam Board web dashboard and the desktop app.

## Testing

- Update the tests that read the old pane titles, the old footer format and the reversed selected line.
- Add tests for:
  - the green, bold border and title of the focused pane, with no title background
  - the default-color border and title of the unfocused pane
  - rounded corners
  - the blue background of the selected line in the focused pane
  - the bold selected line in the unfocused pane
  - the yellow PR number and the green Repos version
  - the blue footer key list in lazygit's format

## Assumptions

- The target is lazygit's default theme: active border green and bold, inactive border default, selected line background blue, options text blue, rounded borders.
- Popups keep the green, bold border at all times, since lazygit draws a popup as the focused view.
