# Tasks: session-20261210-1938-43af7c9

### T1: The filter module
- source: plan task 1
- status: done
- commit: .@75f4e9c

**Files:**
- Create: `app/tui/src/filter.rs`
- Modify: `app/tui/src/lib.rs` (add `pub mod filter;` in alphabetical order)

**Interfaces:**
- Consumes: `crate::board::Row` (`branch`, `pr`, `author`, `title()`), `crate::model::Pr` (`number`, `title`, `author`).
- Produces:
  - `pub struct Filter { pub query: String, pub typing: bool }`, deriving `Debug, Clone, PartialEq, Eq, Default`.
  - `impl Filter { pub fn typing() -> Filter }`: typing mode, empty query.
  - `impl Filter { pub fn type_key(&mut self, key: KeyEvent) -> Typed }`.
  - `pub enum Typed { Kept, Moved(isize), Removed }`, deriving `Debug, Clone, Copy, PartialEq, Eq`.
  - `pub fn contains(text: &str, query: &str) -> bool`.
  - `pub fn pr_matches(pr: &Pr, query: &str) -> bool`.
  - `pub fn row_matches(row: &Row, query: &str) -> bool`.

- [ ] **Step 1: Write the failing tests** in a `#[cfg(test)] mod tests` at the end of `filter.rs`

```rust
#[test]
fn contains_ignores_case_and_trims_the_query() {
    assert!(contains("Fix Footer", " footer "));
    assert!(contains("Fix Footer", "FOOT"));
    assert!(contains("Écrire", "écr"));
    assert!(contains("abc", ""));
    assert!(contains("abc", "   "));
    assert!(!contains("abc", "x"));
}

#[test]
fn a_pr_matches_its_number_title_and_author() {
    let pr = pr(212, "Jam Board TUI", "octonato", "jb-tui");

    for query in ["212", "#21", "#212", "board", "OCTO"] {
        assert!(pr_matches(&pr, query), "{query}");
    }

    for query in ["jb-tui", "#3", "2121"] {
        assert!(!pr_matches(&pr, query), "{query}");
    }
}

#[test]
fn a_row_matches_its_branch_number_title_and_author() {
    let with_pr = Row { pr: Some(pr(87, "Retry budget", "alice", "retry")), author: "alice".to_string(), ..row("retry") };
    let with_stats = Row { stats: Some(WorktreeStats { title: Some("fix: footer keys".to_string()), ..WorktreeStats::default() }), ..row("fix-footer") };

    for query in ["retry", "#87", "budget", "ALICE"] {
        assert!(row_matches(&with_pr, query), "{query}");
    }

    for query in ["fix-footer", "footer keys", "me"] {
        assert!(row_matches(&with_stats, query), "{query}");
    }

    assert!(!row_matches(&with_stats, "#87"));
    assert!(!row_matches(&with_pr, "/w/"));
}

#[test]
fn type_key_edits_moves_and_applies() {
    let mut filter = Filter::typing();

    assert_eq!(filter.type_key(press(Char('a'))), Typed::Kept);
    assert_eq!(filter.type_key(KeyEvent::new(Char('B'), KeyModifiers::SHIFT)), Typed::Kept);
    assert_eq!(filter.query, "aB");

    assert_eq!(filter.type_key(press(Backspace)), Typed::Kept);
    assert_eq!(filter.query, "a");

    assert_eq!(filter.type_key(press(Up)), Typed::Moved(-1));
    assert_eq!(filter.type_key(press(Down)), Typed::Moved(1));
    assert!(filter.typing);

    assert_eq!(filter.type_key(press(Enter)), Typed::Kept);
    assert_eq!(filter, Filter { query: "a".to_string(), typing: false });
}

#[test]
fn enter_on_a_blank_query_and_esc_remove_the_filter() {
    let mut filter = Filter::typing();
    filter.type_key(press(Char(' ')));

    assert_eq!(filter.type_key(press(Enter)), Typed::Removed);
    assert_eq!(Filter::typing().type_key(press(Esc)), Typed::Removed);
}

#[test]
fn keys_held_with_command_or_control_add_nothing() {
    let mut filter = Filter::typing();

    assert_eq!(filter.type_key(KeyEvent::new(Char('r'), KeyModifiers::SUPER)), Typed::Kept);
    assert_eq!(filter.type_key(KeyEvent::new(Char('x'), KeyModifiers::CONTROL)), Typed::Kept);
    assert_eq!(filter.query, "");
}
```

The test helpers `press(code)`, `pr(number, title, author, branch)` and `row(branch)` follow the helpers of `app.rs` tests: `row(branch)` is a row of `o/r` at `/w/{branch}` on `branch`, without PR or stats, authored by `"me"`.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test -p jam-board-tui filter::` in `app/`
Expected: compile errors, `Filter` and the functions are not defined.

- [ ] **Step 3: Implement the module**

- `contains`: trim the query; a blank query gives `true`; else compare `text.to_lowercase()` and `query.to_lowercase()` with `str::contains`.
- `pr_matches`: `contains` on `format!("#{}", pr.number)`, `pr.title` and `pr.author`.
- `row_matches`: `contains` on `row.branch`, `#{number}` of `row.pr`, `row.title()` and `row.author`.
- `type_key`:
  - A `Char` with `CONTROL` or `SUPER` held: `Kept`, query unchanged.
  - `Char(c)`: push `c`, `Kept`.
  - `Backspace`: pop, `Kept`.
  - `Up`: `Moved(-1)`. `Down`: `Moved(1)`.
  - `Enter`: `Removed` when the trimmed query is empty, else set `typing = false` and give `Kept`.
  - `Esc`: `Removed`.
  - Any other key: `Kept`.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `cargo test -p jam-board-tui filter::` in `app/`
Expected: 6 tests pass.

- [ ] **Step 5: Run the gate**

Run: `just build` in `app/`
Expected: exits 0.

### T2: Filter the Worktrees pane
- source: plan task 2
- status: done
- commit: .@eb7afc0

**Files:**
- Modify: `app/tui/src/app.rs`
- Modify: `app/tui/src/ui.rs`
- Modify: `app/tui/src/help.rs`
- Modify: `GLOSSARY.md`

**Interfaces:**
- Consumes: Task 1's `Filter`, `Filter::typing`, `Filter::type_key`, `Typed`, `row_matches`.
- Produces:
  - `App` field `worktree_filter: Option<Filter>` and `pub fn worktree_filter(&self) -> Option<&Filter>`.
  - `fn items<'a>(board: &'a Board, pane: Pane, hidden: &Hidden, filter: Option<&Filter>) -> Vec<Item<'a>>` in `app.rs`.
  - `fn draw_filter<'a>(frame: &mut Frame, block: Block<'a>, filter: Option<&Filter>, area: Rect) -> (Block<'a>, Rect)` in `ui.rs`. With a filter, it renders `block` in `area`, draws the filter bar on the last inner line, and gives `Block::new()` with the inner area above the bar. Without one, it gives `block` and `area` unchanged.
  - `const FILTER_KEYS: [(&str, &str); 2] = [("enter", "apply"), ("esc", "clear")];` in `ui.rs`.

- [ ] **Step 1: Write the failing app tests** in `app.rs` tests

Add the helpers `fn type_text(app: &mut App, text: &str)`, which presses each character, and `fn paths(app: &App) -> Vec<String>`, the paths of `app.items(Pane::Worktrees)`.

```rust
#[test]
fn slash_and_typed_text_narrow_the_worktrees_by_branch_number_title_and_author() {
    let footer = Row { stats: Some(WorktreeStats { title: Some("Fix footer".to_string()), ..WorktreeStats::default() }), ..row("c", None) };
    let mut board = board(&["feat-a", "feat-b"], &["x", "y"]);
    board.worktrees.push(footer);
    let mut app = app(with_repo(board, None));

    for (query, expected) in [
        ("FEAT-B", vec![MAIN.to_string(), worktree("feat-b")]),
        ("#2", vec![MAIN.to_string(), worktree("y")]),
        ("pr 1", vec![MAIN.to_string(), worktree("x")]),
        ("alice", vec![MAIN.to_string(), worktree("x"), worktree("y")]),
        ("footer", vec![MAIN.to_string(), worktree("c")]),
        ("zzz", vec![]),
    ] {
        app.key(press(Char('/')));
        type_text(&mut app, query);

        assert_eq!(paths(&app), expected, "{query}");

        app.key(press(Esc));
    }

    assert_eq!(app.worktree_filter(), None);
    assert_eq!(paths(&app).len(), 6);
}

#[test]
fn typing_mode_takes_action_keys_into_the_query() {
    let mut app = app(with_repo(board(&["a"], &[]), None));
    app.key(press(Char('/')));

    for code in [Char('q'), Char('h'), Char('j'), Char('k'), Char('d'), Char('1'), Char('2'), Char('?'), Char('/'), Char('H')] {
        assert_eq!(app.key(press(code)), None, "{code:?}");
    }

    assert_eq!(app.worktree_filter().map(|filter| filter.query.as_str()), Some("qhjkd12?/H"));
    assert_eq!(app.dialog(), None);
    assert_eq!(app.help(), None);
    assert_eq!(app.focus(), Pane::Worktrees);
    assert!(!app.hidden().contains(&worktree("a")));
}

#[test]
fn ctrl_c_quits_and_command_keys_add_nothing_while_typing() {
    let mut app = app(with_repo(board(&["a"], &[]), None));
    app.key(press(Char('/')));

    assert_eq!(app.key(command(Char('r'))), None);
    assert_eq!(app.worktree_filter().map(|filter| filter.query.as_str()), Some(""));
    assert_eq!(app.key(ctrl_c()), Some(Action::Quit));
}

#[test]
fn enter_applies_the_filter_and_the_keys_act_on_the_narrowed_rows() {
    let mut app = app(with_repo(board(&["a", "b", "c"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, "b");

    assert_eq!(app.key(press(Enter)), None);
    assert_eq!(app.worktree_filter(), Some(&Filter { query: "b".to_string(), typing: false }));
    assert_eq!(selected_worktree(&app, Pane::Worktrees), Some(worktree("b")));
    assert_eq!(app.key(press(Char('g'))), Some(Action::Lazygit { worktree: worktree("b") }));

    app.key(press(Down));
    assert_eq!(selected_worktree(&app, Pane::Worktrees), Some(worktree("b")));

    app.key(press(Up));
    assert_eq!(selected_worktree(&app, Pane::Worktrees), Some(MAIN.to_string()));
}

#[test]
fn esc_removes_the_filter_in_both_modes_and_then_dismisses_the_mark() {
    let marked = Row { marked: true, ..row("a", Some(pr(5, "alice"))) };
    let mut app = app(with_repo(Board { worktrees: vec![marked, row("b", None)], repos: vec![] }, None));

    app.key(press(Char('/')));
    type_text(&mut app, "a");
    assert_eq!(app.key(press(Esc)), None);
    assert_eq!(app.worktree_filter(), None);

    app.key(press(Char('/')));
    type_text(&mut app, "a");
    app.key(press(Enter));
    assert_eq!(app.key(press(Esc)), None);
    assert_eq!(app.worktree_filter(), None);

    assert_eq!(selected_worktree(&app, Pane::Worktrees), Some(worktree("a")));
    assert_eq!(app.key(press(Esc)), Some(Action::Dismiss { worktree: worktree("a"), number: 5 }));
}

#[test]
fn slash_on_an_applied_filter_returns_to_typing_with_the_query() {
    let mut app = app(with_repo(board(&["a", "b"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, "b");
    app.key(press(Enter));

    app.key(press(Char('/')));
    type_text(&mut app, "x");

    assert_eq!(app.worktree_filter(), Some(&Filter { query: "bx".to_string(), typing: true }));
}

#[test]
fn enter_on_a_blank_query_removes_the_filter() {
    let mut app = app(with_repo(board(&["a"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, " ");
    app.key(press(Enter));

    assert_eq!(app.worktree_filter(), None);
}

#[test]
fn backspace_widens_and_arrows_move_while_typing() {
    let mut app = app(with_repo(board(&["a", "b", "c"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, "zz");
    assert!(paths(&app).is_empty());

    app.key(press(Backspace));
    app.key(press(Backspace));
    assert_eq!(paths(&app).len(), 4);

    app.key(press(Down));
    assert_eq!(selected_worktree(&app, Pane::Worktrees), Some(worktree("b")));
    assert!(app.worktree_filter().is_some_and(|filter| filter.typing));
}

#[test]
fn arrows_and_row_keys_on_an_empty_narrowed_list_do_nothing() {
    let mut app = app(with_repo(board(&["a"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, "zzz");

    app.key(press(Down));
    app.key(press(Up));
    assert_eq!(app.selected(Pane::Worktrees), None);

    app.key(press(Enter));

    for code in [Char('z'), Char('i'), Char('g'), Char('b'), Char('r'), Char('R'), Char('d'), Enter, Up, Down] {
        assert_eq!(app.key(press(code)), None, "{code:?}");
    }

    assert_eq!(app.key(command(Enter)), None);
    assert_eq!(app.dialog(), None);
}

#[test]
fn a_new_board_keeps_the_worktree_filter() {
    let mut app = app(with_repo(board(&["a", "b"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, "b");
    app.key(press(Enter));

    app.set_board(with_repo(board(&["a", "b", "bb"], &[]), None));

    assert_eq!(paths(&app), vec![MAIN.to_string(), worktree("b"), worktree("bb")]);
    assert_eq!(selected_worktree(&app, Pane::Worktrees), Some(worktree("b")));
}

#[test]
fn the_filter_stays_across_focus_changes_and_slash_does_nothing_in_the_repos_pane() {
    let mut app = app(with_repo(board(&["a", "b"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, "b");
    app.key(press(Enter));

    app.key(press(Char('2')));
    app.key(press(Char('/')));
    app.key(press(Esc));
    assert_eq!(app.worktree_filter(), Some(&Filter { query: "b".to_string(), typing: false }));

    app.key(press(Char('1')));
    assert_eq!(paths(&app), vec![MAIN.to_string(), worktree("b")]);
}

#[test]
fn the_filter_applies_on_top_of_the_hidden_worktrees() {
    let mut app = app(with_repo(board(&["a", "b"], &[]), None));
    app.key(press(Char('/')));
    type_text(&mut app, "b");
    app.key(press(Enter));

    let action = app.key(press(Char('h')));
    assert_eq!(action, Some(Action::SaveHidden(app.hidden().clone())));
    assert!(paths(&app).is_empty());

    app.key(press(Char('H')));
    assert_eq!(paths(&app), vec![MAIN.to_string(), worktree("b")]);
}
```

- [ ] **Step 2: Write the failing UI tests** in `ui.rs` tests

```rust
#[test]
fn the_worktrees_filter_shows_its_bar_and_the_typing_footer() {
    let mut app = app(Some(board()));
    app.key(press(KeyCode::Char('/')));
    for char in "rate".chars() {
        app.key(press(KeyCode::Char(char)));
    }

    let screen = render(&app);

    assert!(index_of(&screen, "/rate█") < index_of(&screen, "[2] repos"));
    assert_eq!(lines_with(&screen, "alice/rate-limit").len(), 1);
    assert!(lines_with(&screen, "jb-tui").is_empty());
    assert!(lines_with(&screen, "octonato/jam-factory").is_empty());

    let footer = screen.last().unwrap();
    assert!(footer.contains("enter apply  esc clear"), "{footer}");
    assert!(!footer.contains("z zed"), "{footer}");

    app.key(press(KeyCode::Enter));
    let screen = render(&app);

    assert!(lines_with(&screen, "/rate█").is_empty());
    assert_eq!(lines_with(&screen, " /rate").len(), 1);
    assert!(screen.last().unwrap().contains("z zed"));
}

#[test]
fn the_worktrees_filter_without_a_match_shows_its_text_and_bar() {
    let mut app = app(Some(board()));
    app.key(press(KeyCode::Char('/')));
    for char in "zzz".chars() {
        app.key(press(KeyCode::Char(char)));
    }

    let screen = render(&app);

    assert_eq!(lines_with(&screen, "No matching worktrees").len(), 1);
    assert_eq!(lines_with(&screen, "/zzz█").len(), 1);
}
```

Update the existing UI tests:
- `KEY_LIST` gets `  / filter` before `  ? help`.
- `the_footer_shows_the_keys_and_the_version` renders with `render_sized(&app, 160, 32)`. The key list grows to 137 columns, so the version no longer fits in 140.
- `the_help_lists_every_section_and_key` renders with `render_sized(&app, 140, 48)`.
- `a_short_screen_scrolls_the_help`: after scrolling to the end, assert that `│ Filter ` and `Move the selection while typing` each show on one line, in place of the `│ PRs modal ` and `  Close` asserts. Keep the asserts before the scroll.

- [ ] **Step 3: Run the tests to verify they fail**

Run: `cargo test -p jam-board-tui` in `app/`
Expected: compile errors on `worktree_filter` and `Filter`, then the new tests fail.

- [ ] **Step 4: Implement the Worktrees pane filter in `app.rs`**

- Add the field and its getter.
- `items` takes `filter: Option<&Filter>`. In the Worktrees pane, a row shows when `hidden` keeps it and it matches `row_matches(row, &filter.query)`. Every caller passes `self.worktree_filter.as_ref()`.
- In `board_key`, before the match: when `worktree_filter` is in typing mode, route the key to `fn worktree_filter_key(&mut self, key: KeyEvent) -> Option<Action>`. It applies `type_key`, puts the filter back on `Kept` and `Moved`, drops it on `Removed`, reselects the panes, and moves the selection on `Moved(delta)`. It gives `None`.
- New match arms in `board_key`, guarded by `self.focus == Pane::Worktrees`:
  - `Char('/')`: set `typing = true` on the filter, or create `Filter::typing()`. Reselect the panes.
  - `Esc` while a filter exists: drop it and reselect the panes.

- [ ] **Step 5: Implement the drawing in `ui.rs`**

- `draw_filter` as the Interfaces block says. The bar line is ` /{query}` in `Color::Yellow` with `Modifier::BOLD`, plus `█` in typing mode.
- In `draw_pane`, after the loading check, pass the Worktrees pane block through `draw_filter` with `app.worktree_filter()`. The Repos pane passes `None`.
- The Worktrees pane with no line shows `No matching worktrees` while a filter exists, else `No worktrees`.
- `key_list`: after the help check, give `FILTER_KEYS` when no modal is open and the Worktrees filter is in typing mode.
- `KEYS` gets `("/", "filter")` before `("?", "help")`.

- [ ] **Step 6: Update the help page in `help.rs`**

- Board section: add `("/", "Filter the Worktrees pane")` after `("↑ ↓ k j", "Move the selection")`.
- Add a fifth section, last, titled `Filter`:
  - `("enter", "Apply the filter")`
  - `("esc", "Remove the filter, typed or applied")`
  - `("backspace", "Delete the last character")`
  - `("↑ ↓", "Move the selection while typing")`
- `SECTIONS` becomes `[Section; 5]`. `line_count_holds_titles_keys_and_blank_lines` asserts `29 + 5 + 4`.

- [ ] **Step 7: Add the glossary entry**

In `GLOSSARY.md`, after the **Help page** paragraph:

```markdown
**Filter**: The query typed after `/` in the Worktrees pane or the PRs modal of the Jam Board TUI. It keeps only the lines that match it.
```

- [ ] **Step 8: Run the tests to verify they pass**

Run: `cargo test -p jam-board-tui` in `app/`
Expected: every test passes.

- [ ] **Step 9: Run the gate**

Run: `just build` in `app/`
Expected: exits 0.

### T3: Filter the PRs modal
- source: plan task 3
- status: done
- commit: .@490e3f9

**Files:**
- Modify: `app/tui/src/app.rs`
- Modify: `app/tui/src/ui.rs`
- Modify: `app/tui/src/help.rs`

**Interfaces:**
- Consumes: Task 1's `Filter`, `Typed`, `pr_matches`. Task 2's `draw_filter` and `FILTER_KEYS`.
- Produces:
  - `PrList` field `filter: Option<Filter>` and `pub fn filter(&self) -> Option<&Filter>`.
  - `pub fn shown_prs<'a>(repo: &'a RepoRow, filter: Option<&Filter>) -> Vec<&'a Pr>` in `app.rs`: the PRs of `repo_prs(repo)` that match the filter.
  - `reselect_pr` and `move_pr` take `prs: &[&Pr]`. `PrList::selected` indexes the shown PRs.
  - `modal_key` takes `key: KeyEvent`.

- [ ] **Step 1: Write the failing app tests** in `app.rs` tests

Add the helper `fn shown(app: &App) -> Vec<u64>`: the numbers of `shown_prs` for the repo at `MAIN` and the open modal's filter. Each test opens the modal with `app.key(press(Char('2')))` and `app.key(press(Enter))` on a board from `with_repo(board(&[], &[]), Some(vec![pr(7, "alice"), pr(8, "bob"), pr(12, "carol")]))`.

```rust
#[test]
fn slash_narrows_the_prs_modal_by_number_title_and_author() {
    // open the modal
    for (query, expected) in [("8", vec![8]), ("#1", vec![12]), ("pr 7", vec![7]), ("BOB", vec![8]), ("o", vec![8, 12]), ("zzz", vec![])] {
        app.key(press(Char('/')));
        type_text(&mut app, query);

        assert_eq!(shown(&app), expected, "{query}");
        assert!(app.modal().is_some(), "{query}");

        app.key(press(Esc));
    }

    assert_eq!(shown(&app), vec![7, 8, 12]);
}

#[test]
fn c_checks_out_the_selected_narrowed_pr() {
    // open the modal
    app.key(press(Char('/')));
    type_text(&mut app, "carol");

    assert_eq!(app.modal().and_then(PrList::filter).map(|filter| filter.query.as_str()), Some("carol"));
    assert_eq!(app.modal().and_then(PrList::selected), Some(0));

    app.key(press(Enter));

    assert_eq!(app.key(press(Char('c'))), Some(checkout(&repo_row(Some(prs)), &pr(12, "carol"), false)));
}

#[test]
fn esc_in_the_prs_modal_removes_the_filter_then_closes() {
    // open the modal
    app.key(press(Char('/')));
    type_text(&mut app, "bob");
    app.key(press(Esc));
    assert!(app.modal().is_some_and(|modal| modal.filter().is_none()));

    app.key(press(Char('/')));
    type_text(&mut app, "bob");
    app.key(press(Enter));
    app.key(press(Esc));
    assert!(app.modal().is_some_and(|modal| modal.filter().is_none()));

    app.key(press(Esc));
    assert_eq!(app.modal(), None);
}

#[test]
fn closing_the_prs_modal_drops_its_filter() {
    // open the modal
    app.key(press(Char('/')));
    type_text(&mut app, "bob");
    app.key(press(Enter));
    app.key(press(Esc));
    app.key(press(Esc));

    app.key(press(Enter));

    assert_eq!(app.modal().and_then(PrList::filter), None);
    assert_eq!(shown(&app), vec![7, 8, 12]);
}

#[test]
fn a_new_board_keeps_the_prs_modal_filter_and_its_pr() {
    // open the modal
    app.key(press(Char('/')));
    type_text(&mut app, "o");
    app.key(press(Enter));
    app.key(press(Down));
    assert_eq!(app.modal().and_then(PrList::selected), Some(1));

    app.set_board(with_repo(board(&[], &[]), Some(vec![pr(9, "dora"), pr(12, "carol"), pr(8, "bob")])));
    assert_eq!(shown(&app), vec![9, 12, 8]);
    assert_eq!(app.modal().and_then(PrList::selected), Some(1));

    app.set_board(with_repo(board(&[], &[]), Some(vec![pr(8, "bob")])));
    assert_eq!(shown(&app), vec![8]);
    assert_eq!(app.modal().and_then(PrList::selected), Some(0));
}

#[test]
fn the_prs_modal_filter_leaves_the_worktree_filter_alone() {
    let mut app = app(with_repo(board(&["a"], &[]), Some(vec![pr(7, "alice"), pr(8, "bob")])));
    app.key(press(Char('/')));
    type_text(&mut app, "a");
    app.key(press(Enter));

    app.key(press(Char('2')));
    app.key(press(Enter));
    assert_eq!(app.modal().and_then(PrList::filter), None);

    app.key(press(Char('/')));
    type_text(&mut app, "bob");

    assert_eq!(app.worktree_filter(), Some(&Filter { query: "a".to_string(), typing: false }));
    assert_eq!(shown(&app), vec![8]);
}
```

- [ ] **Step 2: Write the failing UI tests** in `ui.rs` tests

```rust
#[test]
fn the_prs_modal_filter_shows_its_bar_its_count_and_the_typing_footer() {
    let mut app = app(Some(board()));
    app.key(press(KeyCode::Char('2')));
    app.key(press(KeyCode::Enter));
    app.key(press(KeyCode::Char('/')));
    for char in "bob".chars() {
        app.key(press(KeyCode::Char(char)));
    }

    let screen = render(&app);
    let modal = &screen[index_of(&screen, "PRs octonato/jam-factory (1/2)")..];

    assert_eq!(lines_with(modal, "/bob█").len(), 1);
    assert_eq!(lines_with(modal, "#305").len(), 1);
    assert!(lines_with(modal, "#212").is_empty());
    assert!(screen.last().unwrap().contains("enter apply  esc clear"));

    app.key(press(KeyCode::Enter));
    let screen = render(&app);

    assert!(lines_with(&screen, "/bob█").is_empty());
    assert_eq!(lines_with(&screen, " /bob").len(), 1);
    assert!(screen.last().unwrap().contains("c checkout  r review  / filter  ? help  esc close"));
}

#[test]
fn the_prs_modal_without_a_match_shows_its_text_and_bar() {
    // open the jam-factory modal as above, then type "zzz"
    assert_eq!(lines_with(&screen, "No matching PRs").len(), 1);
    assert_eq!(lines_with(&screen, "/zzz█").len(), 1);
}
```

Update `the_prs_modal_shows_the_prs_of_its_repo`: its footer assert becomes `c checkout  r review  / filter  ? help  esc close`.

- [ ] **Step 3: Run the tests to verify they fail**

Run: `cargo test -p jam-board-tui` in `app/`
Expected: compile errors on `PrList::filter` and `shown_prs`, then the new tests fail.

- [ ] **Step 4: Implement the PRs modal filter in `app.rs`**

- `key` passes the whole `KeyEvent` to `modal_key`.
- `modal_key` works on `shown_prs(repo, modal.filter.as_ref())`:
  - In typing mode, apply `type_key`. On `Kept`, reselect the PR. On `Moved(delta)`, move it. On `Removed`, drop the filter and reselect. The modal stays open.
  - `Char('/')`: set `typing = true` on the filter, or create `Filter::typing()`, then reselect.
  - `Esc` with a filter: drop it, reselect, keep the modal open. `Esc` without one closes the modal.
  - `c`, `r`, `?` and the arrows work as today, on the shown PRs.
- `set_board` and `main_action` build the selection from `shown_prs`. `main_action` opens the modal with `filter: None`.

- [ ] **Step 5: Implement the drawing in `ui.rs`**

- `draw_modal` renders `Clear`, then passes the block through `draw_filter` with `modal.filter()`.
- The title count is `({shown}/{total})` while a filter exists, else `({total})`.
- `None` PRs still show `Loading…` and an empty listing `No open PRs`. A listing with PRs and no shown PR shows `No matching PRs`.
- The table rows are the shown PRs.
- `key_list` gives `FILTER_KEYS` when the open modal's filter is in typing mode. With no modal, it keeps Task 2's Worktrees check.
- `MODAL_KEYS` gets `("/", "filter")` before `("?", "help")`.

- [ ] **Step 6: Update the help page in `help.rs`**

- PRs modal section: add `("/", "Filter the PRs")` before `("esc", "Close")`.
- `line_count_holds_titles_keys_and_blank_lines` asserts `30 + 5 + 4`.

- [ ] **Step 7: Run the tests to verify they pass**

Run: `cargo test -p jam-board-tui` in `app/`
Expected: every test passes.

- [ ] **Step 8: Run the gate**

Run: `just build` in `app/`
Expected: exits 0.

### T4: A Reset dialog that opens during filter typing takes the typed keys, so `y` runs `git reset --hard`
- source: round 1 F1
- status: done
- commit: .@328a283

**Problem:** `set_outcome` opens `Dialog::Reset` whenever no dialog is open. The typing mode of the Worktrees filter and of the PRs modal filter is not a dialog, so this guard misses it. `App::key` sends keys to a dialog before the modal or the board, so the rest of the query goes to the Reset dialog, and a typed `y` confirms it. `branch::reset` then runs `git reset --hard <upstream>`, and uncommitted changes are lost.

**Location:** `app/tui/src/app.rs:292` (`set_outcome`); the routing is at `app.rs:329`, the modal typing at `app.rs:402`.

**Suggested fix:** In `set_outcome`, open the Reset dialog only when no dialog is open and neither filter is in typing mode: the Worktrees filter, or the filter of the open PRs modal. This extends the existing rule that drops the outcome while a dialog is open. Add a test for each filter: start typing, send `Outcome::ConfirmReset(reset())`, and assert that no dialog opens and that a following `y` goes into the query.

### T5: No test pins the selected PR when the modal filter narrows the list
- source: round 1 F2
- status: done
- commit: .@e5ccd22

**Problem:** The code keeps the selected PR when the modal filter changes or a new board arrives, but no test fails when that logic breaks. Two mutations pass all tests: in `modal_key` (`app/tui/src/app.rs:425`), replacing `move_pr(reselect_pr(modal.selected, &prs), &prs, delta)` with `move_pr(modal.selected, &prs, delta)`; and in `set_board` (`app.rs:205`), passing `None` instead of `modal.filter.as_ref()` to `shown_prs`. Under the first, selecting #8 among #7, #8 and #12 and typing `/o` moves the selection to #12, so `c` checks out the wrong PR.

**Location:** `app/tui/src/app.rs:425` and `app.rs:205`.

**Suggested fix:** Add two tests in `app.rs`, on `modal_app()` (PRs #7 alice, #8 bob, #12 carol). First: select #8 with `Down`, type `/o`, and expect `PrList::selected` to be `Some(0)`, and `c` after `Enter` to check out #8. Second: select #8, apply `/o` with `Enter`, push a board that still holds #7, #8 and #12, and expect `Some(0)` on #8. Confirm each test fails under its mutation, then restore the code.
