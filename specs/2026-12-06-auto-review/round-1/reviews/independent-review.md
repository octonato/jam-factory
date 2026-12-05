NEEDS WORK

## Findings

1. **should-fix**: a post whose record fails is reported as "Could not post", and the board offers to post it again.
   Locations: `app/core/src/server/submit.rs:99` (gh runs, then `record` at `submit.rs:219`), `app/core/dashboard/dashboard.html:4396` and `dashboard.html:3612`.
   Rationale: `submitted.md` is the only guard against a second post. When `create_file` fails after gh succeeds, the round stays postable. The board then tells the user "Could not post round N's comment: Posted <url>, ...", which invites a retry. This breaks "a round is posted once; the board never posts it again".
   Evidence: I ran two scenario tests in a throwaway copy of `f4ad6e9`.
   - Server: set `create_failure` for the first POST, then clear it and POST again. Result: `REVIEW second status 200 gh calls 2`, so the same round was posted twice.
   - Dashboard: `submitApp` with a 500 reply `Posted https://github.com/o/r/pull/42#pullrequestreview-7, but could not write submitted.md: store down`. The message shown was `Could not post round 1's comment: Posted https://..., but could not write submitted.md: store down`. The head then showed an enabled `<button ... data-action="submit" ...>Submit</button>`. A second click and OK sent a second `api/submit/o/r/main/s?round=1`.

2. **should-fix**: no test covers the guard against two posts at once from a double click or two windows.
   Location: `submit.rs:79`.
   Rationale: only `SUBMIT_LOCK`, held from the `submitted.md` check until the record is written, stops two concurrent requests from both passing the check and both running gh. No test runs two requests at once, so a refactor can narrow the lock without any test failing.
   Evidence: mutation in a throwaway copy. I inserted `drop(_lock);` right after the `postable(...)` match, which releases the lock before the gh call. All 10 `server::submit` tests still passed, and `cargo clippy -p jam-board-core --all-targets -- -D warnings` stayed clean.

3. **nit**: the Done step tells the user to post with Submit only in the Claude plugin.
   Location: `claude-plugin/skills/review/SKILL.md:173`.
   Rationale: `codex-plugin`, `gemini-plugin` and `antigravity-plugin` `skills/review/SKILL.md` have the same Done step but did not get the line. Earlier commits such as 18ccb5f and 68428b5 changed all four review skills together.

4. **nit**: the message of commit abc94b4 says "A later round reads this file to tell our findings apart from other reviewers' findings."
   Rationale: no skill reads `submitted.md` at `f4ad6e9`. `git grep submitted.md` finds only docs and the board. The sentence describes work that is not built yet and could survive the squash.

## Questions

- The problem asks for a posted round to show "when it was posted and a link to the review on GitHub, in the viewer and on the round's Comment node". The Comment node gets the `posted {time}` note and a `submitted` link that opens the file (`dashboard.html:3824`). It has no direct GitHub link. Is a file link the intended reading for the node?
- `gh api repos/{owner}/{repo}/pulls/N/reviews` posts to PR N of the repo that gh picks from the worktree's remotes (upstream, then github, then origin). The session records no PR repo or URL. If that remote is not the PR's base repo, the review lands on another repo's PR #N. `fetch-comments.sh` resolves the repo the same way, so this follows the existing convention. Should the post pin the repo instead?

## Verification

- Target: commits `1609328..f4ad6e9` (abc94b4, 32eae6b, f4ad6e9). The checkout HEAD is `f4ad6e9`, with a clean tree.
- `node --test app/core/dashboard/dashboard.test.cjs`: 476 passed, 0 failed.
- `cargo test --locked -p jam-board-core --all-targets`: 268 unit, 49 `tests/server.rs` and 12 `version_script` tests passed.
- `cargo fmt --all -- --check`: clean. `cargo clippy -p jam-board-core --all-targets --locked -- -D warnings`: clean.
- Mutation and scenario tests: `git worktree add` was refused outside the sandbox. I used `git archive f4ad6e9 app` instead, extracted it under `$TMPDIR`, edited only that copy and then deleted it.
  - Removing the lock line compiled, with dead-code warnings, and all submit tests passed.
  - Releasing the lock early compiled cleanly, and all submit tests passed.
  - The two record-failure scenarios behaved as finding 1 describes.
- Read and checked against the problem:
  - the gh call: `-f` raw fields and `event=COMMENT`
  - the marker drop and empty-body refusal
  - the latest-round, done-stage, PR and not-yet-posted checks on server and board
  - `create_file`, which goes through MCP `write_file` with no `expected_version` and fails with `exists`
  - the store's `check_path`, which has no allowlist
  - the single `jam-factory-server` process behind every window
  - the hidden Submit while editing, and `s` against `⌘S`
  - the glossary, README and state docs
