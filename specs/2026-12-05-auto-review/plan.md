# Start a review from the worktree page: implementation plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** `r` on the worktree page, or a Review button on the worktree card, opens a new Claude tab that runs `claude "/jam:review"` in a linked worktree whose branch has an open PR.

**Architecture:** The server gets a new terminal program, `review`, built like `claude` and run through `terminalWrapper`. The dashboard opens a tab of that program with a free name from `review`, `review 2`, … and binds it to `r` and to a new card action. Both show only when `worktreePrs` holds an open PR for the worktree's branch.

**Tech Stack:** Rust (`app/core/src/server/terminal.rs`), plain JavaScript in `app/core/dashboard/dashboard.html`, Node tests in `app/core/dashboard/dashboard.test.cjs`.

**Spec:** `spec.md` of this session.

## Global Constraints

- The key is `r`. The button title is `Start a review (r)`. The help text is `Start a review in a new tab`.
- The server program name is `review`. It runs the login shell with `-l -i -c` and the command string `claude "/jam:review"`. No mode flag.
- Tab names: `review`, `review 2`, `review 3`, …; the first name no open tab of the worktree holds.
- Only linked worktrees with an open PR on their branch. Never the main checkout.
- Run `just test` and `just check` in `app/` before each commit. Comments follow the repo's comment rules: one sentence, state what the thing does.

## Review Focus

1. The PR list has not loaded yet: `r` does nothing and the card has no Review button. Test in Task 2.
2. Another window opened a review tab: the server lists it, so the next tab gets the next free name. Test in Task 2.
3. `r` typed in a terminal goes to the program, not to the board. Test in Task 2.
4. `r` on a session item with unsaved editor changes asks to discard them; cancel opens no tab. Test in Task 2.
5. ⌘R reloads the page and starts no review. Test in Task 2.

---

### Task 1: The `review` terminal program

**Files:**
- Modify: `app/core/src/server/terminal.rs:199-216` (`program_for` and its doc comment)
- Test: `app/core/src/server/terminal.rs:752-799` (`program_for_maps_names`, `program_for_runs_every_name_through_the_wrapper`)
- Modify: `README.md:203` (the `terminalWrapper` paragraph)

**Interfaces:**
- Produces: `GET /api/terminal?path=…&program=review&name=…` opens a terminal. `/api/terminals` lists it with `"program": "review"`.

- [ ] **Step 1: Write the failing tests**

In `program_for_maps_names`, add:

```rust
let review = |name: &str| {
    let args = ["-l", "-i", "-c", "claude \"/jam:review\""].map(str::to_string).to_vec();
    Some((name.to_string(), args))
};
assert_eq!(program("review", Some("/bin/fish")), review("/bin/fish"));
assert_eq!(program("review", None), review("/bin/zsh"));
```

In `program_for_runs_every_name_through_the_wrapper`, add:

```rust
assert_eq!(
    program("review", &["sb"]),
    sb(&["/bin/bash", "-l", "-i", "-c", "claude \"/jam:review\""])
);
```

- [ ] **Step 2: Run the tests to verify they fail**

Run: `cargo test --locked -p jam-factory-core program_for` in `app/` (use the crate name from `app/core/Cargo.toml`).
Expected: FAIL, `program("review", …)` is `None`.

- [ ] **Step 3: Add the `"review"` arm to `program_for`**

It returns `Program { name: login_shell(shell), args: ["-l", "-i", "-c", "claude \"/jam:review\""] }`. Add `review` to the doc comment's list of names.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `just test` and `just check` in `app/`.
Expected: PASS.

- [ ] **Step 5: Update `README.md:203`**

Add the review tab to the list: "a review tab runs `$SHELL -l -i -c 'claude "/jam:review"'`".

- [ ] **Step 6: Commit**

---

### Task 2: The `r` key opens a review tab

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
  - constants near `REMOVE_WORKTREE_KEY` (`:1329`)
  - `SHORTCUTS` sections **Worktree page** (`:1410-1425`) and **Session item** (`:1444-1459`)
  - `openWorktreeTerminal` (`:4962-4972`)
  - `sessionKey` (`:5986-6020`) and `worktreeKey` (`:6031-6044`)
- Test: `app/core/dashboard/dashboard.test.cjs`
- Modify: `README.md` (a paragraph before the `d` paragraph at `:255`)

**Interfaces:**
- Consumes: the `review` program of Task 1.
- Produces, for Task 3:
  - `REVIEW_KEY = 'r'`
  - `hasOpenPr(path: string): boolean`: true when `findWorktree(path)` is not null and `worktreePr(found.repo, found.worktree)` is not undefined.
  - `startReview(path: string): void`: goes to the worktree page of `path` when another page shows, as `openWorktree` does, then calls `openWorktreeTerminal(path, 'review')`.
  - `reviewTabName(path: string): string`: the first of `review`, `review 2`, `review 3`, … that no tab in `worktreeTerms.get(path)?.tabs` holds as `tab.name`.

- [ ] **Step 1: Add a test helper**

`reviewApp(path = fixLogin.path, sessions = [], prsReply = prsJson(prList))`: a dashboard on `worktreeHashOf(path)` after one poll and `settle()`. Its fetcher answers `api/repos` with `prRepos()`, `api/sessions` with `sessions`, `api/prs?path=` with `prsReply()`, `api/prs/cached?` with 404, `api/terminals` with 404 unless the test overrides it, and each POST with 204. It returns `{ app, posts, ...terminalStubs(app) }`. Follow `worktreeApp` (`:2653`) and `checkoutApp` (`:5299`).

- [ ] **Step 2: Write the failing tests**

- `r opens a review tab on a worktree with an open PR`:
  - `press(app, 'r')` returns true.
  - `sockets[0].url` is `ws://127.0.0.1:8731/api/terminal?path=${encodedFixLogin}&program=review&name=review&cols=100&rows=30`.
  - `tabNames(app)` is `['review*']`.
  - A second `r` gives `name=review%202` and `['review', 'review 2*']`. Earlier tabs stay.
  - `clickTab(app, 'close', first.id)`, then `r`, gives `name=review` and `['review 2', 'review*']`.
- `r opens a review tab from the GitHub item and from a session item`:
  - From `githubHash(fixLogin.path)`: hash becomes `worktreeHashOf(fixLogin.path)` and `tabNames` is `['review*']`.
  - From a session item of a session whose `worktree` is `fixLogin.path`: same result.
- `r does nothing without an open PR`:
  - On `pathA` (no PR on `alpha`), `press(app, 'r')` returns false and `sockets.length` is 0.
  - On `sdkMain`, same.
  - With `prsReply` a promise that never resolves, on `fixLogin.path`, same.
- `a review tab of another window takes its name`: `api/terminals` lists `{ id: 8, path: fixLogin.path, program: 'review', name: 'review', renamed: false, state: 'idle', command: null }`. After a poll, `r` opens `name=review%202`.
- `r in a terminal or with Cmd starts no review`:
  - `press(app, 'r', {}, { closest: (s) => (s === '#term-view' ? {} : null) })` opens no socket.
  - `press(app, 'r', { metaKey: true })` returns false and opens no socket.
- `r on a session item with unsaved changes asks first`: press `w`, edit the editor value, press `r`. The modal text is `Discard your changes?`. `closeModal(app, 'cancel')` leaves `sockets.length` at 0 and the hash unchanged. Follow the test at `:2840`.
- The test at `:1225` also checks `REVIEW_KEY` in **Worktree page** and **Session item**.

- [ ] **Step 3: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`.
Expected: the new tests FAIL.

- [ ] **Step 4: Implement**

- Add `REVIEW_KEY` with a one-line comment next to `REMOVE_WORKTREE_KEY`.
- Add `hasOpenPr`, `reviewTabName` and `startReview` near `openWorktree`.
- In `openWorktreeTerminal`, name a `review` tab `reviewTabName(path)`. Keep `shell N` and the plain program name for the others.
- In `worktreeKey`, after the `REMOVE_WORKTREE_KEY` branch: on `REVIEW_KEY`, return false unless `hasOpenPr(path)`; else `startReview(path)` and return true.
- In `sessionKey`, before the `WORKTREE_KEYS` lookup: on `REVIEW_KEY`, take `sessionWorktree(session)`; return false when it is null or `!hasOpenPr(path)`; else `confirmDiscard(() => startReview(path))` and return true.
- Add `{ keys: ['r'], text: 'Start a review in a new tab' }` after the `t` row of **Worktree page** and of **Session item**.

- [ ] **Step 5: Update `README.md`**

Add a paragraph before the `d` paragraph (`:255`): press `r` on the worktree page of a linked worktree whose branch has an open PR, or click the Review button on its card. Jam Board opens a new tab that runs `claude "/jam:review"` and shows it. It names the tabs `review`, `review 2`, and so on, and reuses a name once its tab closes. Without an open PR, the page has neither the key nor the button.

- [ ] **Step 6: Run the tests to verify they pass**

Run: `just test` and `just check` in `app/`.
Expected: PASS.

- [ ] **Step 7: Commit**

---

### Task 3: The Review button on the worktree card

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
  - `ACTION_ICONS` (`:1261-1272`): a `review` icon
  - a `REVIEW_ACTION` constant next to `DETACH_ACTION` (`:1292`)
  - `worktreePrHtml` (`:2254-2266`)
  - `onWorktreeCardAction` (`:2744-2753`)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes: `startReview(path)` from Task 2.
- Produces: `REVIEW_ACTION = { action: 'review', title: 'Start a review (r)', icon: ACTION_ICONS.review }`.

- [ ] **Step 1: Write the failing tests**

- Update `the worktree card is the row of the open PR…` (`:4801`): the actions are `['review', 'lazygit', 'iterm', 'zed', 'intellij', 'github']`.
- `the Review button opens a review tab`: on `reviewApp()`, the card holds `data-action="review" title="Start a review (r)"`. `clickCard(app, 'review')` opens `name=review` and `tabNames` is `['review*']`. A second click opens `review 2`.
- `the Review button opens a review tab from a session item`: on a session item of `fixLogin.path`, `clickCard(app, 'review')` goes to `worktreeHashOf(fixLogin.path)` and shows `['review*']`.
- `the worktree card has no Review button without an open PR`: on `pathA`, on `sdkMain`, and on `fixLogin.path` while the PR list is pending, the card has no `data-action="review"`.

- [ ] **Step 2: Run the tests to verify they fail**

Run: `node --test core/dashboard/dashboard.test.cjs` in `app/`.
Expected: the new and updated tests FAIL.

- [ ] **Step 3: Implement**

- Add the `review` icon in the 16×16 stroke style of the other icons, such as a magnifier.
- `worktreePrHtml` renders `actionButtons([REVIEW_ACTION, ...worktreeActions()])`. The plain worktree card keeps `worktreeActions()`.
- `onWorktreeCardAction`: on `review`, call `startReview(path)` when `worktreeView.item` is null, else `confirmDiscard(() => startReview(path))`, as the `lazygit` branch does.

- [ ] **Step 4: Run the tests to verify they pass**

Run: `just test` and `just check` in `app/`.
Expected: PASS.

- [ ] **Step 5: Commit**
