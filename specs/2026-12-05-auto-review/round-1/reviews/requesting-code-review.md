## Review: `r` key and Review button start a review (b3f1fb8..1b357b3)

I reviewed the diff in one pass and read the code around it. That code covers key dispatch, `confirmDiscard`, `render`/`opensOnGithub`, `syncTerminals`, `findWorktree`/`worktreePr`, `program_for`/`wrapped`, the terminal list, `GLOSSARY.md` and `AGENTS.md`. I also ran the tests and two mutations against a scratch copy.

**Verification run:**
- `node --test core/dashboard/dashboard.test.cjs`: 462 of 462 pass.
- `cargo fmt --check`: clean.
- `cargo clippy --all-targets --locked -D warnings`: clean.
- `cargo test --locked --all-targets --no-fail-fast`: every target passes except 38 tests in jam-board-core. All 38 fail on `failed to openpty: Operation not permitted`, or on a socket that closed empty because of it. That is the sandbox, not a finding. The new `program_for_maps_names` and `program_for_runs_every_name_through_the_wrapper` pass.

### Strengths
- The gate is right. `hasOpenPr` (`app/core/dashboard/dashboard.html:5175`) needs `findWorktree` and `worktreePr`.
  - `findWorktree` searches only `repo.worktrees`, so the main checkout never qualifies, even when its branch has a PR.
  - `worktreePr` returns `undefined` until `worktreePrs.path` matches the repo, which covers the PR list that has not loaded.
  - The card button uses the same `worktreePr` result, so the key and the button can never disagree.
- `startReview` adds the tab before the hash change gets rendered. `opensOnGithub` therefore sees a tab and does not send the Terminal item to the GitHub item in the app. Coming from a session item or the GitHub item lands on the Terminal item with the new tab selected.
- `reviewTabName` reads the tab names this window holds, including tabs `syncTerminals` took from other windows. The "first free name" rule is implemented and tested, including reuse after a close and a tab taken from the server list.
- The server side is small and correct. `review` goes through `login_shell` and `wrapped`, as `claude` does. Both the plain and the wrapped argv are unit-tested. State tracking and the terminal list do not depend on the program name, so a review tab gets the attention, busy and idle states for free.
- The tests cover:
  - the Terminal item, the GitHub item and the session item
  - the discard prompt with both cancel and OK
  - a terminal that has focus and Cmd+r
  - pending PRs, no PR and the main checkout
  - the button on the Terminal item and on a session item
  - the shortcuts-table coverage test

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

**1. No test covers `r` on a session item of a worktree without an open PR.** `app/core/dashboard/dashboard.html:6046`
- **What's wrong:** `sessionKey` has its own open-PR guard, separate from the one in `worktreeKey`: `if (path === null || !hasOpenPr(path)) return false`. All the "does nothing" tests use `reviewApp(path)`, which lands on the Terminal item (`app/core/dashboard/dashboard.test.cjs:5759`, 'r does nothing without an open PR'). None drives a session item.
- **Evidence:** I changed line 6046 to `if (path === null) return false` in a scratch copy. All 462 dashboard tests still pass. That mutant starts a review from the session item of any linked worktree, PR or not. This breaks the spec rule "Without an open PR … `r` does nothing" for session items.
- **Why it matters:** The spec names session items as a bar item the key must cover. The code is correct today, but nothing would catch a regression.
- **Fix:** Add a session-item case to 'r does nothing without an open PR'. Use `reviewApp(pathA, [sessionAt('s1', pathA)])`, then navigate to `#/o/r/main/s1` and assert `press(app, 'r') === false` with no sockets. A pending-PR variant on `fixLogin` would also close the "not loaded" side.

#### Minor (Nice to Have)
None that pass the finding rules.

### Recommendations
- `startReview` (`dashboard.html:5190`) repeats the two-line "go to the worktree page" block of `openWorktree` (`dashboard.html:5167`). A shared helper would keep them in step. This is not a failure, just a suggestion.
- Question, not a finding: `r` now means "Check out the PR and open Claude in a tab" on the PRs page, and "Start a review" on the worktree page. The spec chose this. Confirm the different meaning on the two pages is intended.

### Declined to judge
- **Card Review button with unsaved changes on a session item: no test.** A mutant that calls `startReview` without `confirmDiscard` (`dashboard.html:2758`) passes every test, and it would start the tab before the discard prompt. I dropped it under rule 3: the sibling lazygit card button has the same untested path.
- **Duplicate names across two windows.** Two windows on the same worktree can both name a tab `review` if each presses `r` before its next terminals poll. I dropped it under rule 3: the shell numbering (`terms.shells`) has the same race.
- **Wrappers that re-join argv.** A `terminalWrapper` that joins argv into one string, such as `ssh vm "$@"`, would split `claude "/jam:review"` and run plain `claude`. I dropped it under rule 2: keeping argv intact is the wrapper's job, and the repository ships no wrapper.
- **`r` while the GitHub view has focus.** In the app, `r` does not reach the board while the GitHub view has the focus. I dropped it under rule 3: `d`, `g`, `t`, `o`, `e` and `i` behave the same there.
- **No `GLOSSARY.md` entry for "review tab" or "Review button".** I dropped it under rule 3 and `AGENTS.md`'s own skip rule: the glossary does not define the shell, Claude or lazygit tabs either, or the other card buttons.
- **A PRs-page `r` does not reuse a review tab.** `showWorktreeProgram(path, 'claude')` matches only `program === 'claude'`, so it opens a plain Claude tab next to a review tab. I set it aside because the plan does not cover the PRs page, and the behaviour looks intended.
- **Commit order.** The README paragraph in 2fcdfb2 mentions the Review button, which only arrives in 1b357b3. I set it aside because the range is reviewed as a whole.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The feature matches the plan on every point: the key on all bar items, the button, the gating, the wrapper, new tabs named by the free-name rule, the help and the README. Builds and lints are clean. The one gap is a missing negative test for the session-item gate, which a mutation shows nothing protects.
