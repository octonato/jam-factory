# Verify: b3f1fb8..1b357b3

- target: b3f1fb8..1b357b3
- repo: /Users/renato/Sources/octonato/jam-factory/auto-review
- branch: octonato/auto-review
- head: 1b357b3
- pr: none
- run: factory:octonato/jam-factory/auto-review/session-20261205-1651-b3f1fb8/round-1/

## Reviewers

- superpowers:requesting-code-review: random pick, 251 changed lines.

## Findings

### F1: No test covers `r` on a session item without an open PR
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:6046
- source: **superpowers:requesting-code-review**

`sessionKey` has its own open-PR guard, separate from the guard in `worktreeKey` (dashboard.html:6085). Every case in 'r does nothing without an open PR' (app/core/dashboard/dashboard.test.cjs:5759) lands on the Terminal item. No test presses `r` on a session item of a worktree without an open PR.

**Evidence:** I changed dashboard.html:6046 to `if (path === null) return false` in a scratch copy. `node --test dashboard.test.cjs` then passed 462 of 462 tests. This mutant starts a review from the session item of any worktree, with or without a PR. That breaks the rule in README.md:255: "Without an open PR, the page has neither the key nor the button." The sibling `d` key has this negative test on a session item: 'd does nothing on a session without a listed worktree' (dashboard.test.cjs:7180).

**Suggested fix:** Add session-item cases to 'r does nothing without an open PR'. Call `reviewApp(pathA, [sessionAt('s1', pathA)])` and navigate to `#/o/r/main/s1`. Then assert that `press(app, 'r')` returns false and opens no socket. Add the same case for `fixLogin.path` with a pending PR reply, to cover the PR list that has not loaded.

## Dropped

- F2: No `GLOSSARY.md` entry for "review tab" or "Review button": fails rule 3: GLOSSARY.md defines no shell, Claude or lazygit tab, and none of the other card buttons.
- F3: The README paragraph in commit 2fcdfb2 names the Review button, which only lands in 1b357b3: fails rule 4: at 1b357b3 the README and the code agree, so no reader meets a wrong README.
- F4: The card Review button's discard prompt on a session item has no test: fails rule 3: the sibling lazygit card button (dashboard.html:2761) has the same untested `confirmDiscard` path. Only the key paths have discard tests, at dashboard.test.cjs:4155 for `g` and dashboard.test.cjs:5787 for `r`.
- F5: `r` on the PRs page opens a plain Claude tab next to a review tab: fails rule 4: `showWorktreeProgram` (dashboard.html:5157) matches only `program === 'claude'`, so it opens the Claude tab that the PRs-page `r` exists to open. The diff does not change the PRs-page `r`.
- F6: Two windows on one worktree can both name a tab `review`: fails rule 3: shell numbering has the same race. `openWorktreeTerminal` bumps `terms.shells` locally (dashboard.html:4973), and only the next terminals poll syncs it (dashboard.html:5103). `reviewTabName` (dashboard.html:5181) reads the same synced tab list.
- F7: `startReview` repeats the route block of `openWorktree`: fails rule 4: dashboard.html:5190 and dashboard.html:5167 hold the same two lines, but no behaviour goes wrong.
- F8: `r` does not reach the board while the GitHub view has focus in the app: fails rule 3: `r` goes through the same `worktreeKey` dispatch (dashboard.html:6084) as `d`, `g`, `t`, `o`, `e` and `i`, which behave the same there.
- F9: A `terminalWrapper` that re-joins argv, such as `ssh vm "$@"`, splits `claude "/jam:review"` and runs plain `claude`: fails rule 2: app/core/src/server/terminal.rs:212 passes the command as one argv entry, and keeping argv intact is the wrapper's job. The repository ships no wrapper.

## Open questions

- Q1: On the PRs page, `r` checks out the PR and opens Claude in a tab. On the worktree page, `r` starts a review. Is the different meaning on the two pages intended?
- Q2 (F5): Should `r` on the PRs page show an existing review tab of the worktree instead of opening a plain Claude tab next to it?
