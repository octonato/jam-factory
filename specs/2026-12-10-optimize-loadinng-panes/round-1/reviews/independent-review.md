**Verdict: NEEDS WORK**

**Findings**

- **should-fix — `app/tui/src/poll.rs:122–129`: Keep usable GitHub cache fields when reporting the latest fetch error.** `app/core/src/server/repo_github.rs:219–245` deliberately stores the previous name/version alongside a failed-fetch error. The new cache cycle drops that entire reply. Starting the TUI after a successful server fetch followed by a failed GraphQL poll therefore shows the fallback repo name and no version throughout the outage, despite the requested metadata being available in the server cache. Publish the usable cached fields while also reporting the error.
  - **Evidence:** In a detached temporary worktree at the reviewed head, added a reproduction supplying `RepoGithub { name: Some("Project"), version: Some("v2"), error: Some("graphql down") }` to a fresh `Feed`. `cargo test -p jam-board-tui poll::tests::cached_metadata_is_visible_when_the_last_fetch_failed -- --exact` failed: rendered name was `"r"`, expected `"Project"`. The error itself was reported correctly.

**Questions**

None.

**Verification**

Reviewed `aeaf945cbce7daf81da144b03d8d742c6361c014..b6b2c2a121a0a98f4275cf9d00900b863da52c87`, including surrounding server and TUI code and repository `AGENTS.md`.

- `cargo test -q -p jam-board-tui -p jam-board-core` passed on macOS with local socket permissions: 362 core unit tests, 62 core integration tests, 169 TUI unit tests, and 2 configuration tests. The initial sandboxed attempt failed on restricted sockets/process inspection; the unrestricted rerun passed.
- `git diff --check aeaf945..b6b2c2a` passed.
- Required mutation check in a detached temporary worktree: changed automatic PR reads from cached to uncached. `poll::tests::a_cycle_calls_only_cached_and_local_routes` failed as expected, demonstrating that this guard is exercised.
- Examined startup delivery order, cache-only reads, deletion tombstones and late stats, worker bounds, failure preservation, pane grouping/ordering, and author-based delete warnings. No other concrete regression found.
- Removed the temporary worktree; the reviewed checkout is unchanged.
