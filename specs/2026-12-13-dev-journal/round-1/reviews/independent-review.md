NEEDS WORK

## Findings

1. **must-fix**: `app/store/src/journal/markers.rs:52` (`start_marker`, and `dev_marker` at `markers.rs:57`), used at `app/store/src/journal/mod.rs:197` and `mod.rs:224`. The journal keys every block, stub and dev line on the bare session id. Session ids are unique only within their branch folder.
   - Ids are `{category}-{YYYYMMDD-HHMM}-{head}` (`app/store/src/sessions.rs:181`), and `free_name` checks only the branch folder. Two build or vibe sessions on two branches of one repo get the same id when they start in the same minute from the same commit. All of the org's sessions write to one agent journal. The second session's write replaces the first session's block, and their dev lines replace each other. This breaks "No write may lose or corrupt another session's entry" when parallel worktrees branch from the same tip of main.
   - Evidence: a probe test in the throwaway worktree called `start_session` for `feat-a` and `feat-b`, both with head `ce1d6b0`. Both got the id `session-20261213-1059-ce1d6b0`. Then it called `journal_agent` for A ("Feature A") and for B ("Feature B"). The day file held only `## foo · feat-b · Feature B`, and the assertion "session A's block is gone" fired.

2. **should-fix**: `app/store/src/journal/day.rs:168`. The nav line starts with `<!-- jam:nav -->`. CommonMark reads a line that starts with `<!--` as an HTML block, so the parser never turns the nav line's links into links.
   - The prev, next and cross-journal links show as raw text, such as `[← 2026-12-13](2026-12-13-acme-agent.md) · [dev journal](…)`. This breaks "The journals link to each other and across days". It also makes `README.md:780` wrong where it says GitHub and the VS Code preview follow the links and hide the markers.
   - Evidence: `markdown-it` (the engine of the VS Code preview) rendered a sample day file. It printed `<!-- jam:nav -->[← 2026-12-13](2026-12-13-acme-agent.md) · [dev journal](2026-12-15-acme-dev.md)` verbatim, with no `<a>`. On the same page, the heading, the stub and the dev line rendered as expected. GitHub's cmark-gfm follows the same HTML-block rule. I did not test Obsidian.

3. **should-fix**: `day.rs:91` (`anchor`), with the review title at `claude-plugin/skills/review/SKILL.md:136` and its three ports. The heading of every review session holds a raw `#`, and `anchor` encodes only spaces.
   - Evidence: for the title `Review of acme/foo#42`, markdown-it renders the dev line's `agent log` link as `href="2026-12-13-acme-agent.md#foo%20%C2%B7%20review-42%20%C2%B7%20Review%20of%20acme/foo#42"`. Obsidian reads `#` in a link subpath as a nested-heading separator (`Note#Heading#Subheading`). The link then looks for a heading `…acme/foo` with a child heading `42`. As a result, no dev line or stub of a review session reaches its journal block. I did not test this in Obsidian.

4. **should-fix**: `mod.rs:1207` (`two_threads_write_two_sessions_on_one_day`). This test stands for the concurrency requirement, but it still passes without the journal lock.
   - Evidence: I replaced the `files::lock_file(...)` call at `mod.rs:163` with `()`. All 64 `journal::` tests passed, and the concurrency test passed on 3 runs. Each write renders its whole block again from `journal.json`, so the next write repairs a lost update. Only a race between the two final writes would fail the test.

5. **nit**: `app/mcp/src/tools.rs:589`. The `journal_agent` description says the tool updates the block "in today's agent journal". On a later day, it updates the block on its start day and adds a stub to today's file. The wording in `state.md` is accurate.

## Questions

- **One dev line per review round?** The problem asks for one dev entry per review round, including a round with no findings. `upsert_dev_line` keys on the session, so a second round on the same day replaces the first round's line. `journal_dev_twice_on_one_day_replaces_the_line` asserts this. `README.md:750` and `GLOSSARY.md:34` say "one short line per finished session".
  - Keep the current rule: the dev journal shows only the last round of each day, and the agent block keeps the `Round N` bullets.
  - Give each round its own line: the dev marker needs a round key, and a resumed round must not write its line twice.
- **A broken nav line stops new days.** Suppose someone deletes or rewords the nav line of the latest day. Then `link_next` (`mod.rs:376`) fails with `bad_journal` on every write that opens a new day. The org's journal stops until someone restores the line. Is that better than skipping the next link?
- **Journal rule in `/jam:resume`.** `/jam:resume` reads `take/SKILL.md` with "Skip its other sections". The **Rules** section of that file gets no journal rule, unlike feedback, just-vibe and review. The Spec and triage steps name **Journal** directly, so this likely works. Is a one-line rule worth adding?

## Verification

- Target: `ce1d6b0..f8a9248`, reviewed at `f8a9248`. I ran every command in a throwaway worktree at `f8a9248`, on Linux with toolchain 1.95.0, and removed the worktree afterwards.
- `cargo test --locked -p jam-factory-store -p jam-factory-mcp`: the store passed 201 tests, and the mcp passed 74 + 10 + 3 + 25.
- `cargo clippy --all-targets -- -D warnings` on the store and the mcp: clean. `cargo fmt --all --check`: clean.
- The crates that depend on the store (`jam-board-core`, `jam-factory-server`, `jam-board`, `jb`) pass, except `jam-board`'s `poll::tests::a_poll_sends_the_agent_states`. That test creates its worktree in the crate folder. Here the crate folder was under `/tmp`, so the code skipped it as a temp folder. The diff touches no file of that crate.
- I ran the lock mutation and the same-id probe described above. For the render checks, I ran `markdown-it` on sample journal files built from the expected output in the tests.
- Not run: the dashboard node test, Obsidian, and the skills end to end.
