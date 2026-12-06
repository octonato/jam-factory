## Review of 1609328..f4ad6e9 (post a review round's comment from Jam Board)

I reviewed all 17 files in one pass. Checks I ran:
- `node --test app/core/dashboard/dashboard.test.cjs`: 476/476 pass.
- `cargo test -p jam-board-core submit`: 10/10 pass.
- `cargo clippy --all-targets --locked -D warnings`: clean.
- `cargo fmt --check`: clean.

The full core suite fails only in the pty/terminal tests and one worktree test that opens terminals. The sandbox blocks PTYs, and none of those files are in the diff. I built into a target folder outside the repo, so the checkout was not touched.

### Strengths
- The server checks every condition before it runs `gh`: review flow, stage done, latest round, PR present, `submit.md` present, not posted yet, a body that is not empty, and an existing worktree. Each refusal is a 409 with a readable reason, and a table-driven test covers all eight (`each_unpostable_round_is_409_without_gh`).
- One process-wide `SUBMIT_LOCK` covers the whole sequence: first read, `gh` call, record. Together with `create_file`, which fails with `exists`, this blocks a second post from a second window. Only `jam-factory-server` starts the HTTP server, so one lock is enough.
- `-f body=…` is a raw field, so a body that starts with `@` is never read as a file. The request uses `event=COMMENT` only.
- The record format is documented in all four `state.md` files, and the record stores the exact body that was posted.
- The client blocks posting in several ways. The modal stops a double click. The `submitting` flag stops a second key press. The editor hides the button. The GitHub link is shown only for `https://` URLs and is escaped. The tests check real behaviour: the POST URLs and the head HTML, not mocks of internals.
- `McpStore::create_file` uses `write_file` without `expected_version`. That call returns `exists` for an existing file, and the MCP stdio tests already cover it.

### Issues

#### Critical (must-fix)
None.

#### Important (should-fix)

**1. After a post whose record failed, the board offers Submit again and a second click posts a duplicate review.**
- Where: `app/core/src/server/submit.rs:124` (`postable`) and submit.rs:221 (`record`), plus `app/core/dashboard/dashboard.html:4385` (4385-4401).
- What goes wrong: `gh` posts the review, but `create_file` fails, or gh's reply is missing `id`, `html_url` or `submitted_at`. The server then returns 500 "Posted <url>, but could not write submitted.md". Nothing on the server remembers the post. `postable` only checks whether `submitted.md` exists.
- On the client, the dialog says "Could not post round N's comment: Posted https://…, but could not write submitted.md: …". Then `poll()` runs, `postableRound` finds no `submitted.md`, and the Submit button comes back. A user who reads "Could not post" clicks again, and a second review appears on the coworker's PR.
- Why it matters: the spec says "A round is posted once; the board never posts it again." The trigger is rare (store or disk failure, or MCP respawn failure), but the result is a duplicate public comment.
- Evidence: I added this probe to a copy of the code exported into the scratchpad. It passes, so `gh` runs twice for one round:
  ```rust
  f.store.create_failure = Some(StoreError::Io("disk".to_string()));
  let first = post_to(&f, TARGET, &runner);
  let second = post_to(&f, TARGET, &runner);
  assert_eq!(runner.calls().len(), 2); // passes
  ```
  `a_failed_record_write_is_500_with_the_url` checks only the first reply.
- Fix: keep an in-memory set of posted (session, round) pairs under `SUBMIT_LOCK`, and refuse a round in that set even when `submitted.md` is missing. Also show the partial-success reply without the "Could not post" prefix.

**2. The Comment node has no link to the review on GitHub (please confirm whether this was intended).**
- Where: dashboard.html:3824 and dashboard.html:5857 (`notePosted`).
- What: the spec says "A posted round shows when it was posted and a link to the review on GitHub, in the viewer and on the round's Comment node." The viewer head has both the time and the link. The Comment node gets the note `posted {time}` and a `submitted` link, which opens the local `round-N/submitted.md`. It has no GitHub link.
- Evidence: the test `the Comment node of a posted round shows the note and the submitted link` asserts `links` equals `[{ label: 'submitted', … }]` only. The README now describes it the same way.
- If the local link was a deliberate choice, update the spec. Otherwise add the review URL to the node.

#### Minor (nit)

**3. The new Done-step line exists only in the Claude plugin.**
- `claude-plugin/skills/review/SKILL.md:173` adds "Tell me to post the comment with Submit on Jam Board."
- `codex-plugin/skills/review/SKILL.md:170`, `gemini-plugin/skills/review/SKILL.md:169` and `antigravity-plugin/skills/review/SKILL.md:170` have the same Done step without that line.
- Earlier review-skill commits (18ccb5f, 68428b5, 6f8206d) changed the plugins together. This change updated `state.md` in all four plugins but `SKILL.md` in only one.
- Effect: Codex, Gemini and Antigravity users are never told about Submit.

### Recommendations / questions
- **Question:** `gh api repos/{owner}/{repo}/…` resolves the repo through gh's placeholder logic. The session's `pr` comes from `gh pr view`, which uses gh's smarter base-repo resolution. In a clone with several remotes and `gh repo set-default`, could the two pick different repos? I could not check gh's behaviour offline. Deriving owner/repo from the PR URL in `request.md`, or setting `GH_REPO`, would remove the doubt.
- **Question:** the review is attached to the PR's latest commit, not to `reviewedHead`. If the author pushed between the review and the click, GitHub records our review against commits it never covered. Passing `commit_id` has its own cost: it fails with 422 after a force-push. Raising this as a question, not a finding.

### Declined to judge
- Whether a later round reads `submitted.md` to tell our findings apart from other reviewers' findings. The spec states the purpose but does not require a reader in this change, and no skill reads it yet.
- Posting is refused once the worktree is removed. The spec is silent, and the server gives the reason.
- The `gh` call has no timeout and holds the global lock. Sibling `gh` calls in `prs.rs` have no timeout either.
- An archived session can be posted through a direct API call. The board never lists archived sessions.
- A `(duplicates removed)` marker with CRLF or trailing spaces is not stripped. The factory writes LF through MCP.
- After success there is a short window, before `poll()` returns, where `s` still opens the confirm dialog. The server answers 409, so nothing is posted twice.
- Failures in the pty/terminal tests: the sandbox blocks PTYs, and those files are not in the diff.

### Assessment
**Ready to merge?** With fixes.

**Reasoning:** The server checks and the client behaviour are sound and well tested. Issue 1 breaks the "never posts twice" requirement on a rare error path. Issue 2 looks like a missed part of the spec that needs a decision.

Scratch copy with the probe test: /private/tmp/claude-502/s/029409847434/scratchpad/copy/app/core/src/server/submit.rs
