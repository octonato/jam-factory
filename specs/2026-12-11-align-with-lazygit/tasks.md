# Tasks: session-20261211-2012-050fe27

### T1: Pane frames and popups
- source: plan task 1
- status: done
- commit: .@d36c63f

Global constraints of the plan:
- Change only `app/tui/src/ui.rs`.
- Keep the pane arrangement: Worktrees over Repos, at full width.
- Keep every worktree line color except the PR number. `merged` stays `Color::Magenta`. The filter bar stays yellow and bold.
- Colors: focus green `Color::Green` + `Modifier::BOLD`; unfocused frame `Color::Reset`; selected line background `Color::Blue`; footer keys `Color::Blue`; help keys `Color::Cyan`; PR number `Color::Yellow`; Repos version `Color::Green`.
- Run the gates from `app/`: `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked -p jam-board`.

**Files:**
- Modify: `app/tui/src/ui.rs:153-162` (`draw_pane` block), `:271-304` (`title`, `title_style`, `border_style`), `:591-598` (`draw_modal` block), `:635-637` (`draw_dialog` block), `:709-713` (`draw_help` block), `:737-749` (`help_lines` styles)
- Test: `app/tui/src/ui.rs` `tests` module

**Interfaces:**
- Produces, in the `tests` module: `fn cell_of<'a>(buffer: &'a Buffer, text: &str) -> &'a Cell`, the cell under the first character of `text` on the only line of `buffer` that holds it. Later tasks use it.
- Produces: `fn frame(focused: bool) -> Block<'static>`, a bordered block with `BorderType::Rounded` and `border_style(focused)`. Every block in the file starts from it.

**Step 1: Write the failing tests**

Add `cell_of` to the `tests` module. Then add:

```rust
#[test]
fn the_focused_pane_has_a_green_title_without_background() {
    let buffer = buffer(&app(Some(board())));

    let title = cell_of(&buffer, "[1]-Worktrees");
    assert_eq!(title.fg, Color::Green);
    assert_eq!(title.bg, Color::Reset);
    assert!(title.modifier.contains(Modifier::BOLD));

    let screen: Vec<String> = cell_lines(&buffer).map(text).collect();
    let corner = cell_lines(&buffer).nth(index_of(&screen, "[1]-Worktrees")).unwrap()[0].clone();
    assert_eq!(corner.symbol(), "╭");
    assert_eq!(corner.fg, Color::Green);
}

#[test]
fn the_unfocused_pane_has_a_default_title_and_border() {
    let buffer = buffer(&app(Some(board())));

    let title = cell_of(&buffer, "[2]-Repos");
    assert_eq!(title.fg, Color::Reset);
    assert_eq!(title.bg, Color::Reset);

    let screen: Vec<String> = cell_lines(&buffer).map(text).collect();
    let corner = cell_lines(&buffer).nth(index_of(&screen, "[2]-Repos")).unwrap()[0].clone();
    assert_eq!(corner.symbol(), "╭");
    assert_eq!(corner.fg, Color::Reset);
}

#[test]
fn popups_have_a_green_frame_on_the_default_background() {
    // The PRs modal, the help page and the quit dialog.
    // For each: the title cell (modal, help) is Green, bold, bg Reset;
    // the top-left corner is "╭" in Green; a cell inside the frame has bg Reset.
}
```

Write the popup test with the same assertions as the two tests above. Open the PRs modal with `2` then `Enter`, the help page with `?`, the quit dialog with `q`. The help title is `Help`. The modal title is `PRs octonato/jam-factory (2)`. The quit dialog has no title: assert its corner on the line above `Quit jam-board?`.

Add a help test: the key cell of the first key of `help::SECTIONS[0]` is `Color::Cyan`, and its section title cell is bold with `Color::Reset` as foreground.

Replace `"[1] worktrees"` with `"[1]-Worktrees"` and `"[2] repos"` with `"[2]-Repos"` in the existing tests.

**Step 2: Run the tests to verify they fail**

Run: `cargo test --locked -p jam-board ui::tests`
Expected: the new tests fail on the title text, the corner symbol and the colors.

**Step 3: Implement**

- `title(pane)` returns `"[1]-Worktrees"` and `"[2]-Repos"`.
- `title_style(focused)`: `Color::Green` + `BOLD` when focused, else `Style::new().fg(Color::Reset)`. No background.
- `border_style(focused)`: `Color::Green` + `BOLD` when focused, else `Style::new().fg(Color::Reset)`.
- Add `frame(focused)`. Use it in `draw_pane`, `draw_modal` and `draw_help`, and `frame(true)` in `draw_dialog`. The dialog loses its yellow border.
- Remove `.style(Style::new().bg(Color::Black))` from the modal, the dialog and the help page. `Clear` already resets the area.
- `help_lines`: section titles `Style::new().add_modifier(Modifier::BOLD)`; keys `Color::Cyan`.

**Step 4: Run the gates**

Run the three gate commands from `app/`.
Expected: all pass.

### T2: Selected line
- source: plan task 2
- status: done
- commit: .@583a388

Global constraints of the plan:
- Change only `app/tui/src/ui.rs`.
- Keep every worktree line color except the PR number.
- Colors: selected line background `Color::Blue` in the focused pane and the PRs modal; bold, no background, in the unfocused pane.
- Run the gates from `app/`: `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked -p jam-board`.

**Files:**
- Modify: `app/tui/src/ui.rs` `draw_pane` selection, `draw_table`, `draw_modal` call
- Test: `app/tui/src/ui.rs` `tests` module

**Interfaces:**
- Consumes: `cell_of(buffer, text) -> &Cell` in the `tests` module, from T1.
- Produces: `fn draw_table(frame: &mut Frame, block: Block, lines: Lines, selected: Option<usize>, focused: bool, area: Rect)`. The highlight is `Style::new().bg(Color::Blue)` when `focused`, else `Style::new().add_modifier(Modifier::BOLD)`.

**Step 1: Write the failing tests**

Replace the `reversed_lines` helper with `selected_lines(app) -> Vec<String>`: the lines with a cell whose `bg` is `Color::Blue`. Use it in `the_selection_starts_on_the_first_worktree_and_stops_on_main_lines` and `the_prs_modal_shows_the_prs_of_its_repo`. Their assertions stay.

Add:

```rust
#[test]
fn the_selected_line_keeps_its_cell_colors() {
    let buffer = buffer(&app(Some(board())));

    let branch = cell_of(&buffer, "jb-tui");
    assert_eq!(branch.bg, Color::Blue);
    assert_eq!(branch.fg, Color::Cyan);
    assert!(!branch.modifier.contains(Modifier::REVERSED));
    assert!(!branch.modifier.contains(Modifier::BOLD));
}

#[test]
fn the_unfocused_pane_shows_its_selected_line_in_bold() {
    let mut app = app(Some(board()));
    app.key(press(KeyCode::Char('2')));

    let buffer = buffer(&app);

    let branch = cell_of(&buffer, "jb-tui");
    assert!(branch.modifier.contains(Modifier::BOLD));
    assert_eq!(branch.bg, Color::Reset);

    // Exactly one line of the Worktrees pane, other than its header, holds a bold cell.
}
```

Write the last assertion over the lines between `[1]-Worktrees` and `[2]-Repos`, skipping the header line that holds `Worktree`. Main lines draw their `org/repo` in bold: count only lines whose bold cells are not all inside a main line's `org/repo` text, or pick another check that isolates the selected row.

**Step 2: Run the tests to verify they fail**

Run: `cargo test --locked -p jam-board ui::tests`
Expected: the new tests fail; the selection tests fail on the blue background.

**Step 3: Implement**

- `draw_pane` passes `app.selected(pane)` for every pane, and `focused`.
- `draw_modal` passes `true`.
- `draw_table` sets `row_highlight_style` from `focused`, as **Interfaces** says.

**Step 4: Run the gates**

Run the three gate commands from `app/`.
Expected: all pass, including `hidden_rows_and_their_lone_main_line_show_only_with_shift_h`.

### T3: Footer key list
- source: plan task 3
- status: done
- commit: .@b917c95

Global constraints of the plan:
- Change only `app/tui/src/ui.rs`.
- Footer keys `Color::Blue`. Errors, notices and the version keep their look.
- Run the gates from `app/`: `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked -p jam-board`.

**Files:**
- Modify: `app/tui/src/ui.rs` `keys`
- Test: `app/tui/src/ui.rs` `tests` module

**Interfaces:**
- Consumes: `cell_of(buffer, text) -> &Cell` in the `tests` module, from T1.
- Produces: `keys(keys)` returns one blue span per entry, `{label}: {key}`, joined by ` | `, after one leading space.

**Step 1: Write the failing tests**

Rewrite `KEY_LIST` as `"zed: z | intellij: i | lazygit: g | board: o | review: r | refresh: R | delete: d | hide: h | hidden: H | dismiss: esc | reload: ⌘r | filter: / | help: ? | quit: q"`.

Update every footer string in the tests to the new format:
- `a_main_line_lists_its_keys`: `"PRs: enter | worktree: t | github: o | hidden: H | reload: ⌘r | help: ? | quit: q"`.
- `the_prs_modal_shows_the_prs_of_its_repo`: `"checkout: c | review: r | open: o | filter: / | help: ? | close: esc"`.
- `"esc dismiss"` becomes `"dismiss: esc"` in `a_notice_replaces_the_keys`, `the_footer_shows_the_keys_and_the_version` and `an_error_replaces_the_keys`.
- The filter tests: `"apply: enter | clear: esc"`. The help footer: `"scroll: ↑↓ | close: esc"`.

`the_footer_shows_the_keys_and_the_version` renders at `render_sized(…, 200, 32)` so the whole list and the version fit.

Add:

```rust
#[test]
fn the_footer_keys_are_blue() {
    let buffer = buffer(&app(Some(board())));

    assert_eq!(cell_of(&buffer, "zed: z").fg, Color::Blue);
    assert_eq!(cell_of(&buffer, " | intellij").fg, Color::Blue);
}
```

**Step 2: Run the tests to verify they fail**

Run: `cargo test --locked -p jam-board ui::tests`
Expected: the footer tests fail on the format and the color.

**Step 3: Implement `keys`**

Build the spans as **Interfaces** says, every span `Style::new().fg(Color::Blue)`.

**Step 4: Run the gates**

Run the three gate commands from `app/`.
Expected: all pass.

### T4: PR number and Repos version colors
- source: plan task 4
- status: done
- commit: .@8f15e46

Global constraints of the plan:
- Change only `app/tui/src/ui.rs`.
- PR number `Color::Yellow`; Repos version `Color::Green`. `merged` stays `Color::Magenta`. Every other line color stays.
- Run the gates from `app/`: `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked -p jam-board`.

**Files:**
- Modify: `app/tui/src/ui.rs` `repo_cells` version, `number`
- Test: `app/tui/src/ui.rs` `tests` module

**Interfaces:**
- Consumes: `cell_of(buffer, text) -> &Cell` in the `tests` module, from T1.

**Step 1: Write the failing tests**

```rust
#[test]
fn the_pr_number_is_yellow() {
    let mut app = app(Some(board()));
    app.key(press(KeyCode::Char('2')));

    // The worktree line of jb-tui holds #212; the unfocused pane has no blue background.
    assert_eq!(cell_of(&buffer(&app), "#212").fg, Color::Yellow);
}

#[test]
fn the_repos_version_is_green() {
    assert_eq!(cell_of(&buffer(&app(Some(board()))), "v0.4.0").fg, Color::Green);
}

#[test]
fn the_merged_status_stays_magenta() {
    let buffer = buffer(&app(Some(board())));
    let screen: Vec<String> = cell_lines(&buffer).map(text).collect();

    let index = index_of(&screen, "fix-footer");
    let start = column(&screen[index], "merged").unwrap();

    assert_eq!(cell_lines(&buffer).nth(index).unwrap()[start].fg, Color::Magenta);
}
```

`board()` already holds the merged row `fix-footer`, as `status_texts` shows.

If `#212` shows on more than one line, pick the worktree line with `lines_with` and `column` instead of `cell_of`.

**Step 2: Run the tests to verify they fail**

Run: `cargo test --locked -p jam-board ui::tests`
Expected: the PR number and version tests fail on the color.

**Step 3: Implement**

- `number`: `Color::Yellow`.
- `repo_cells` version: `Color::Green`.

**Step 4: Run the gates**

Run the three gate commands from `app/`.
Expected: all pass.

### T5: Dialog text is bright white on the terminal's default background
- source: round 1 F1
- status: done
- commit: .@e2c0216

Location: `app/tui/src/ui.rs:657`, in `dialog_lines`.

Problem: the change removed `bg(Color::Black)` from the dialog block, which `ui.rs:649` now builds with `frame_block(true)`. `dialog_lines` still draws the question and confirm lines in `Color::White` and bold. ratatui's `White` is bright white (ANSI 15, SGR 97). On a light theme such as Solarized Light, the quit, delete, reset and new worktree dialogs lose their text. Only the red warning line stays readable.

Suggested fix: drop `.fg(Color::White)`, so the line reads `let text = Style::new().add_modifier(Modifier::BOLD);`. Add a check to `popups_have_a_green_frame_on_the_default_background` that the dialog text cell has `fg == Color::Reset`.

Run the gates from `app/`: `cargo fmt --all -- --check`, `cargo clippy --all-targets --locked -- -D warnings`, `cargo test --locked -p jam-board`.
