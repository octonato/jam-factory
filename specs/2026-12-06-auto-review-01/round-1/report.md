# Verify: 1609328..f4ad6e9

- target: 1609328..f4ad6e9
- repo: /Users/renato/Sources/octonato/jam-factory/auto-review
- branch: octonato/auto-review
- head: f4ad6e9
- pr: none
- run: factory:octonato/jam-factory/auto-review/session-20261205-1757-1609328/round-1/

## Reviewers

- jam:independent-reviewer: 1208 changed lines
- superpowers:requesting-code-review: 1208 changed lines

## Findings

### F1: The Comment node of a posted round has no link to the review on GitHub
- severity: **should-fix**
- location: app/core/dashboard/dashboard.html:3824
- source: **superpowers:requesting-code-review, jam:independent-reviewer**

Both reviewers quote the requirement: a posted round shows when it was posted and a link to the review on GitHub, "in the viewer and on the round's Comment node". The viewer head has both. The Comment node gets only the note `posted {time}` and a `submitted` button that opens the local `round-N/submitted.md`.

**Evidence:** The test at app/core/dashboard/dashboard.test.cjs:2154 asserts that `comment.links` equals `[{ label: 'submitted', path: 'round-1/submitted.md' }]` and nothing else. The node draws each link as a file button (dashboard.html:4288), and `notePosted` (dashboard.html:5857) adds only the time. No element on the node holds the review's `html_url`. README.md:469 now describes the node the same way.

**Suggested fix:** Add the review URL from `submitted.md` to the Comment node as a link that opens GitHub. If the file link is the intended reading, change the requirement to match the README instead. See Q1.

### F2: No test covers the lock that stops two posts at once
- severity: **should-fix**
- location: app/core/src/server/submit.rs:79
- source: **jam:independent-reviewer**

`SUBMIT_LOCK` is the only guard that keeps two requests from both passing the `submitted.md` check and both running `gh`. The server serves each connection on its own thread (app/core/src/server/mod.rs:174), so two windows, or a click and `s`, can run `post_with` at once. No test runs two posts at once, so a refactor can narrow or drop the lock and no test fails.

**Evidence:** The reviewer mutated a throwaway copy of `f4ad6e9` in two ways. Inserting `drop(_lock);` right after the `postable(...)` match releases the lock before the `gh` call. Deleting the lock line removes it. In both cases, all 10 `server::submit` tests passed and `cargo clippy -p jam-board-core --all-targets -- -D warnings` stayed clean.

**Suggested fix:** Add a test with a runner that blocks inside `gh`. Start the first post on a thread and wait until it is inside the runner. Then start a second post on another thread and release the first. Assert that `gh` ran once and that the second reply is 409 "already posted".

### F3: A post whose record fails can be posted again
- severity: **should-fix**
- location: app/core/src/server/submit.rs:219
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

When `gh` posts the review but `create_file` fails, or gh's reply lacks `id`, `html_url` or `submitted_at`, no `submitted.md` exists. `postable` (submit.rs:167) checks only that file, so the server posts the round again. The board tells the user "Could not post round N's comment: Posted <url>, ..." (app/core/dashboard/dashboard.html:4396). It then shows Submit again, because `postableRound` (dashboard.html:3612) also checks only for `submitted.md`. A second click puts a second public review on the coworker's PR. This breaks "A round is posted once" (README.md:451). The commit-and-archive action (app/core/src/server/commit.rs:129) reports a partial failure the same way, but it makes no such promise, and its retry only adds a local commit.

**Evidence:** Both reviewers ran scenario tests on a copy of the code. On the server, they set `create_failure` for the first POST and then posted again. The result was `REVIEW second status 200 gh calls 2`, and a probe asserting `runner.calls().len() == 2` passed. On the board, a 500 reply `Posted https://github.com/o/r/pull/42#pullrequestreview-7, but could not write submitted.md: store down` showed `Could not post round 1's comment: Posted https://..., but could not write submitted.md: store down`. The head then showed an enabled Submit button. A second click and OK sent a second `api/submit/o/r/main/s?round=1`. The existing test `a_failed_record_write_is_500_with_the_url` (submit.rs:579) checks only the first reply.

**Suggested fix:** Keep an in-memory set of posted (session, round) pairs under `SUBMIT_LOCK`. Add the pair as soon as `gh` succeeds, and refuse a round in the set even when `submitted.md` is missing. Show a reply that starts with "Posted" as a partial success, without the "Could not post" prefix. Add a server test that posts twice after a record failure and asserts one `gh` call.

### F4: Only the Claude plugin's Done step tells the user to post with Submit
- severity: **nit**
- location: claude-plugin/skills/review/SKILL.md:173
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The change adds "Tell me to post the comment with Submit on Jam Board." to the Claude review skill only. The Done steps in codex-plugin/skills/review/SKILL.md, gemini-plugin/skills/review/SKILL.md and antigravity-plugin/skills/review/SKILL.md do not get the line. Codex, Gemini and Antigravity users are never told about Submit. The same change updated `state.md` in all four plugins, and earlier commits such as 18ccb5f and 68428b5 changed all four review skills together.

**Suggested fix:** Add the same line to the Done step of the other three review skills.

### F5: Commit abc94b4 says a later round reads `submitted.md`, but nothing reads it
- severity: **nit**
- location: commit abc94b4 (message body)
- source: **jam:independent-reviewer**

The message says "A later round reads this file to tell our findings apart from other reviewers' findings." At `f4ad6e9`, `git grep submitted.md` finds the file only in the docs, the board and `submit.rs`. No skill reads it. Someone who reads the log will look for a reader that does not exist.

**Suggested fix:** When squashing, drop the sentence or state it as the file's purpose for a later change.

## Dropped

## Open questions

- Q1 (F1): Is the `submitted` file link the intended reading of "a link to the review on GitHub ... on the round's Comment node"? If it is, update the requirement. If not, F1 stands.
- Q2: `gh api repos/{owner}/{repo}/pulls/N/reviews` resolves the repo from the worktree's remotes. The session records no PR repo or URL. If that remote, or `gh repo set-default`, picks a repo other than the PR's base repo, the review lands on another repo's PR #N. `fetch-comments.sh` resolves the repo the same way. Should the post pin the repo, from the PR URL in `request.md` or with `GH_REPO`?
- Q3: The review attaches to the PR's latest commit, not to the head the round reviewed. If the author pushes between the review and the click, GitHub records the review against commits it never covered. Should the post pass `commit_id`, given that it fails with 422 after a force-push?
