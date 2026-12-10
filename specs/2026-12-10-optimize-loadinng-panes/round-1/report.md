# Verify: aeaf945..b6b2c2a

- target: aeaf945cbce7daf81da144b03d8d742c6361c014..b6b2c2a121a0a98f4275cf9d00900b863da52c87
- repo: /Users/renato/Sources/octonato/jam-factory/optimize-loadinng-panes
- branch: octonato/optimize-loadinng-panes
- head: b6b2c2a
- pr: none
- run: factory:octonato/jam-factory/session-20261210-1840-646ef77/round-1/

## Reviewers

- jam:independent-reviewer: 3,465 changed lines.
- superpowers:requesting-code-review: 3,465 changed lines; general-purpose fallback because its template was unavailable.

## Findings

### F1: Keep usable GitHub metadata when the latest fetch fails
- severity: **should-fix**
- location: app/tui/src/poll.rs:122
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

The cache cycle discards the entire GitHub reply when its error is set. Starting the TUI after a successful server fetch followed by a failed GraphQL fetch therefore shows the fallback repository name and no version throughout the outage, even though app/core/src/server/repo_github.rs:219 retains the last good fields alongside the error. The previous poller consumed those cached fields.

**Evidence:** The independent reviewer supplied a fresh Feed with `RepoGithub { name: Some("Project"), version: Some("v2"), error: Some("graphql down"), .. }` in a detached worktree at the reviewed head. `cargo test -p jam-board-tui poll::tests::cached_metadata_is_visible_when_the_last_fetch_failed -- --exact` failed because the rendered name was `"r"` instead of `"Project"`; the error was reported correctly. Code inspection confirms that poll.rs:123 sends no GitHub update for this reply, and the server's test at repo_github.rs:698 verifies that failed background fetches retain name/version with a nonempty error. The neighboring PR cache route in app/core/src/server/prs.rs:511 always returns a null error, so its error guard does not establish the same convention for partially usable cached replies.

**Suggested fix:** Report the error separately and publish the usable cached name/version fields. Add a regression test that starts with an empty Feed and supplies an errored reply containing retained metadata; the existing poll.rs:475 test starts with populated frontend state and supplies empty metadata on failure.

## Dropped

## Open questions
