# Deferred: session-20261211-2012-050fe27

### E1: Commit d36c63f describes changes that land in later commits
- round: 1 (F3)
- location: commit d36c63f, message body
- issue: none

The message of d36c63f lists the blue selection, the `label: key` footer in blue and the yellow PR number. At d36c63f the code still draws the selection with `REVERSED | BOLD`, the old footer with magenta keys, and a magenta PR number. Those changes land in 583a388, b917c95 and 8f15e46.

**Suggested fix:** Trim the d36c63f message to the frames, titles and popup borders it changes. Or squash the range under this message, which then becomes correct.

### E2: Does "every other line color stays" cover the dialog text?
- round: 1 (Q1)
- location: app/tui/src/ui.rs:657
- issue: none

The spec says "every other line color stays". It may cover the dialog text, so it stays white, or only the pane lines, so the dialog text uses the default text color like the other popups.

**Suggested fix:** None given. T5 draws the dialog text in the default text color.

### E3: The pane behind the PRs modal keeps its blue selection
- round: 1 (Q2)
- location: app/tui/src/ui.rs, `draw_pane`
- issue: none

While the PRs modal is open, focus stays on the Repos pane, so its selected line keeps a blue background behind the modal. At 140x32 the `Jam Factory` row shows blue below the modal. Lazygit draws the panel behind a popup as inactive. The old code also reversed that line.

**Suggested fix:** None given. Draw the pane behind the modal with the unfocused bold style.

### E4: A selected main line shows no selection in the unfocused pane
- round: 1 (Q3)
- location: app/tui/src/ui.rs:344
- issue: none

A main line in the Worktrees pane is already cyan and bold. When a main line is selected and the Worktrees pane loses focus, the bold selection adds nothing, so no selection shows. To reproduce: press Up onto `octonato/jam-factory`, then press `2`.

**Suggested fix:** None given.

### E5: The longer footer loses its last keys at common widths
- round: 1 (Q4)
- location: app/tui/src/ui.rs, `keys`
- issue: none

The default key list grew from 136 to 163 characters, plus the version. At 140 or 160 columns, `help: ?` and `quit: q` fall off the footer. `the_footer_shows_the_keys_and_the_version` moved from 160 to 200 columns to fit.

**Suggested fix:** None given. Shrink the list as lazygit's footer does.
