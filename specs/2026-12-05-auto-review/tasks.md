# Tasks: session-20261205-1651-b3f1fb8

### T1: The `review` terminal program
- source: plan task 1
- status: done
- commit: .@24e8157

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

### T2: The `r` key opens a review tab
- source: plan task 2
- status: done
- commit: .@2fcdfb2

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
  - constants near `REMOVE_WORKTREE_KEY` (`:1329`)
  - `SHORTCUTS` sections **Worktree page** (`:1410-1425`) and **Session item** (`:1444-1459`)
  - `openWorktreeTerminal` (`:4962-4972`)
  - `sessionKey` (`:5986-6020`) and `worktreeKey` (`:6031-6044`)
- Test: `app/core/dashboard/dashboard.test.cjs`
- Modify: `README.md` (a paragraph before the `d` paragraph at `:255`)

**Interfaces:**
- Consumes: the `review` program of T1: `GET /api/terminal?path=…&program=review&name=…` opens a terminal that runs `claude "/jam:review"`.
- Produces, for T3:
  - `REVIEW_KEY = 'r'`
  - `hasOpenPr(path: string): boolean`: true when `findWorktree(path)` is not null and `worktreePr(found.repo, found.worktree)` is not undefined.
  - `startReview(path: string): void`: goes to the worktree page of `path` when another page shows, as `openWorktree` does, then calls `openWorktreeTerminal(path, 'review')`.
  - `reviewTabName(path: string): string`: the first of `review`, `review 2`, `review 3`, … that no tab in `worktreeTerms.get(path)?.tabs` holds as `tab.name`.

**Constraints:** The key is `r`. The help text is `Start a review in a new tab`. Only linked worktrees with an open PR on their branch get the key, never the main checkout. Comments follow the repo's comment rules: one sentence, state what the thing does.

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

### T3: The Review button on the worktree card
- source: plan task 3
- status: done
- commit: .@1b357b3

**Files:**
- Modify: `app/core/dashboard/dashboard.html`
  - `ACTION_ICONS` (`:1261-1272`): a `review` icon
  - a `REVIEW_ACTION` constant next to `DETACH_ACTION` (`:1292`)
  - `worktreePrHtml` (`:2254-2266`)
  - `onWorktreeCardAction` (`:2744-2753`)
- Test: `app/core/dashboard/dashboard.test.cjs`

**Interfaces:**
- Consumes, from T2 (already in `dashboard.html`): `startReview(path: string): void` opens a new review tab on the worktree page of `path`; `hasOpenPr(path)`; `reviewApp(path, sessions, prsReply)` in the tests.
- Produces: `REVIEW_ACTION = { action: 'review', title: 'Start a review (r)', icon: ACTION_ICONS.review }`.

**Constraints:** The button title is `Start a review (r)`. It shows only on the worktree card of a linked worktree whose branch has an open PR. Comments follow the repo's comment rules: one sentence, state what the thing does.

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

### T4: No test covers `r` on a session item without an open PR
- source: round 1 F1
- status: done
- commit: .@50ffc7f

**Problem:** `sessionKey` has its own open-PR guard, separate from the guard in `worktreeKey` (dashboard.html:6085). Every case in 'r does nothing without an open PR' (app/core/dashboard/dashboard.test.cjs:5759) lands on the Terminal item. No test presses `r` on a session item of a worktree without an open PR. A mutant that changes dashboard.html:6046 to `if (path === null) return false` passes all 462 dashboard tests, and it starts a review from the session item of any worktree, with or without a PR.

**Location:** app/core/dashboard/dashboard.html:6046 (the `REVIEW_KEY` branch of `sessionKey`); the test is in app/core/dashboard/dashboard.test.cjs:5759.

**Suggested fix:** Add session-item cases to 'r does nothing without an open PR'. Call `reviewApp(pathA, [sessionAt('s1', pathA)])` and navigate to the session item of `s1`. Then assert that `press(app, 'r')` returns false and opens no socket. Add the same case for `fixLogin.path` with a pending PR reply, to cover the PR list that has not loaded. Check that the mutant above now fails the test. Change only the test file. Run `just test` and `just check` in `app/`.
