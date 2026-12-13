# Verify: ce1d6b0..f8a9248

- target: ce1d6b0..f8a9248
- repo: /Users/renato/Sources/octonato/jam-factory/dev-journal
- branch: octonato/dev-journal
- head: f8a9248
- pr: none
- run: factory:octonato/jam-factory/dev-journal/session-20261213-0931-ce1d6b0/round-1/

## Reviewers

- jam:independent-reviewer: ran on every review. The change has 3906 changed lines.
- superpowers:requesting-code-review: ran on every review. The change has 3906 changed lines.

## Findings

### F1: Two sessions with the same id overwrite each other's journal block
- severity: **must-fix**
- location: app/store/src/journal/markers.rs:52
- source: **jam:independent-reviewer**

The journal keys every block, stub and dev line on the bare session id (`start_marker` at markers.rs:52, `dev_marker` at markers.rs:57, used at `app/store/src/journal/mod.rs:197` and mod.rs:224). Session ids are unique only inside one branch folder. All sessions of an org write to the same day file.

**Evidence:** `app/store/src/sessions.rs:181` builds the id as `{category}-{YYYYMMDD-HHMM}-{head}`, and `free_name` (sessions.rs:304) checks only the branch folder. Two sessions on two branches of one repo get the same id when they start in the same minute from the same commit, such as two worktrees cut from one tip of main. `upsert_block` (markers.rs:107) and `upsert_dev_line` (markers.rs:124) then match the other session's block and line and replace them. The reviewer ran a probe: `start_session` for `feat-a` and `feat-b` with head `ce1d6b0` gave both the id `session-20261213-1059-ce1d6b0`. After a `journal_agent` call for each, the day file held only B's block, and the assertion "session A's block is gone" fired. The two sessions also replace each other on every later write. The `two_threads_write_two_sessions_on_one_day` test (mod.rs:1207) uses the distinct ids `session-a` and `session-b`, so it cannot see this.

**Suggested fix:** Put the repo and the branch in the marker key, for the entry, the stub and the dev line, so that the key is unique in the org. Add a test that writes two sessions with one id on two branches and checks that both blocks survive.

### F2: A `#` in a session title breaks the links that point at its block
- severity: **should-fix**
- location: app/store/src/journal/day.rs:91
- source: **jam:independent-reviewer**, **superpowers:requesting-code-review**

`anchor` encodes only spaces (day.rs:91). The heading holds the session title as it is. `/jam:review` sets the title to `Review of {owner/name}#{pr}` (`claude-plugin/skills/review/SKILL.md:136`, and the same line in the other three plugins). Every review session therefore has a heading with a raw `#`, and its stub and `[agent log]` links end in a fragment that holds a second `#`.

**Evidence:** The reviewers rendered a sample file with markdown-it. For the title `Review of acme/foo#42`, the `agent log` link got `href="2026-12-13-acme-agent.md#foo%20%C2%B7%20review-42%20%C2%B7%20Review%20of%20acme/foo#42"`. A fragment may not hold a raw `#`. Obsidian, the viewer the README names (`README.md:780`), reads `#` in a link subpath as a heading-chain separator, so it looks for the heading `…acme/foo` with a child heading `42`. Neither reviewer could run Obsidian. The `anchor_encodes_spaces_only` test (day.rs:225) covers no title with `#`.

**Suggested fix:** Strip `#`, and Obsidian's other reserved characters (`^ | [ ]`), from the title in `render::heading` (`app/store/src/journal/render.rs:56`), so the heading and its anchor agree. Optionally change the review title to `Review of {owner/name} PR {pr}`. Add a render test with a `#` in the title.

### F3: The nav line shows its links as plain text in CommonMark viewers
- severity: **should-fix**
- location: app/store/src/journal/day.rs:168
- source: **jam:independent-reviewer**, **superpowers:requesting-code-review**

`nav_line` starts the line with `<!-- jam:nav -->` and puts the links right after it (day.rs:168). CommonMark starts an HTML block at a line that begins with `<!--`, and the block runs to the line that holds `-->`. The whole nav line then passes through as raw HTML, and the parser never turns the links into links.

**Evidence:** Both reviewers ran markdown-it (the engine of the VS Code preview) on a generated day file. It printed `<!-- jam:nav -->[← 2026-12-13](2026-12-13-acme-agent.md) · [dev journal](2026-12-15-acme-dev.md)` with no `<a>` tag. The heading, the stub and the dev line rendered as expected. GitHub's cmark-gfm follows the same HTML-block rule. Obsidian was not tested. The nav line is the only link between days and between the two journals, so the requirement "The journals link to each other and across days" fails. The claim at `README.md:780` that GitHub and the VS Code preview follow the links is wrong for the same reason. The dev line already puts its marker last (`dev_marker`, markers.rs:57), and that line renders as links.

**Suggested fix:** Put the marker at the end of the nav line, such as `[← …](…) · [dev journal](…) <!-- jam:nav -->`. Match it with `ends_with` in `replace_nav` (`app/store/src/journal/markers.rs:145`). Update the tests that assert the nav text. Add a test that no line other than a marker line starts with `<!--`.

### F4: A second review round on the same day replaces the first round's dev line
- severity: **should-fix**
- location: app/store/src/journal/markers.rs:124
- source: **superpowers:requesting-code-review**, **jam:independent-reviewer**

`upsert_dev_line` finds the line by the session id alone, so a second `journal_dev` call by the same session on the same day replaces the first line. `/jam:review` calls `journal_dev` at the end of every round (`claude-plugin/skills/review/SKILL.md:171`, and the other three plugins). The problem statement asks for one dev entry per review round, including a round with no findings.

**Evidence:** Round 1 ends at 10:00 and writes "Reviewed acme/foo#17, 3 findings". The coworker pushes, and `/jam:review` starts round 2 at 15:00 in the same session (stage `done` routes to a new round, review/SKILL.md:128). The round 2 call replaces the 10:00 line. The `journal_dev_twice_on_one_day_replaces_the_line` test (`app/store/src/journal/mod.rs:1057`) asserts this replacement. `README.md:750` and `GLOSSARY.md:34` say "one short line per finished session", so the change may have chosen this on purpose (see Q1).

**Suggested fix:** Key the dev line on the session and the round for review rounds, for example with an optional `round` argument on `journal_dev`. Keep the replace for the finalize line, so that a retried finalize overwrites. If the author keeps the current rule, change the problem statement and the README table at `README.md:773`.

### F5: The concurrency test still passes without the journal lock
- severity: **should-fix**
- location: app/store/src/journal/mod.rs:1207
- source: **jam:independent-reviewer**

`two_threads_write_two_sessions_on_one_day` stands for the requirement that parallel writes lose nothing. It does not need the lock to pass.

**Evidence:** The reviewer replaced the `files::lock_file(...)` call at mod.rs:163 with `()`. All 64 `journal::` tests passed, and the concurrency test passed on 3 runs. Each write rebuilds its whole block from the session's own `journal.json` (mod.rs:182-197), so the next write repairs a lost update. The test checks only the final text after 20 writes per thread. Only a race between the two last writes can fail it.

**Suggested fix:** Give each session a single write, and run many sessions on many threads, so that no later write can repair a lost update. Check that every session's block is in the file.

### F6: The `journal_agent` description says "today's agent journal"
- severity: **nit**
- location: app/mcp/src/tools.rs:589
- source: **jam:independent-reviewer**, **superpowers:requesting-code-review**

The description says the tool opens or updates the block "in today's agent journal". On a later day, the tool updates the block in the journal of the start day and adds a stub to today's file (`app/store/src/journal/mod.rs:196-206`). The wording in `claude-plugin/skills/take/state.md` is accurate.

**Suggested fix:** Say that the block stays in the agent journal of the day the session started, and that later days get a stub.

### F8: A broken nav line on the previous day blocks every write that opens a new day
- severity: **nit**
- location: app/store/src/journal/mod.rs:376
- source: **jam:independent-reviewer**, **superpowers:requesting-code-review**

`link_next` reads the previous day's file with `read_journal`, which checks every block, and then calls `replace_nav` (markers.rs:142). When that file has a broken marker, or no line that starts with the nav marker, the write fails with `bad_journal`. Every session of the org then fails to write on each new day until someone restores the file. The README documents `bad_journal` for broken markers (`README.md:778`), so this follows the design. See Q2.

**Suggested fix:** Skip the next link when the previous day's file cannot take it, and write the new day.

### F9: Two blocks with one heading share one anchor
- severity: **nit**
- location: app/store/src/journal/render.rs:56
- source: **superpowers:requesting-code-review**

`heading` holds the repo, the branch and the title, with no session id. Two sessions with the same repo, branch and title on the same day get the same heading. An example is a review session that was archived and restarted for the same PR. Every stub and `[agent log]` link then lands on the first block.

**Suggested fix:** Add a short suffix to the heading when the file already holds a block with that heading, or accept this edge.

### F10: The README says GitHub and VS Code follow the links, but the anchors use the Obsidian format
- severity: **nit**
- location: README.md:780
- source: **superpowers:requesting-code-review**

The anchors are `#Heading%20Text` (`anchor`, day.rs:91). GitHub and the VS Code preview slug a heading as `heading-text`, so these links open the file and do not jump to the block. The README says only Obsidian is the target, and then says the other viewers "follow them too".

**Suggested fix:** Reword the sentence together with the fix of F3. Say that the links open the files in every viewer and that the jump to a block works in Obsidian.

## Dropped

- F7: The test helper `today_journal` can fail across midnight: fails rule 3: the existing test `commit_session_commits_and_archives` at app/mcp/src/tools.rs:1201 also reads `chrono::Local::now()` after the tool call.

## Open questions

- Q1 (F4): Does the dev journal hold one line per review round, or one line per finished session? The problem statement says one entry per review round. `README.md:750` and `GLOSSARY.md:34` say one line per finished session. The tests assert the replace. If each round gets its own line, the dev marker needs a round key, and a resumed round must not write its line twice. If the current rule stays, the dev journal shows only the last round of each day, and the agent block keeps the `Round N` bullets.
- Q2 (F8): Is it better to fail the write when the latest day's nav line is deleted or reworded, or to skip the next link? Failing stops the org's journal until someone restores the line. Skipping hides the damage.
- Q3: `/jam:resume` reads `take/SKILL.md` with "Skip its other sections", and the **Rules** section of that file holds no journal rule. The feedback, just-vibe and review skills each have one. The Spec and triage steps name **Journal** directly, so the journal calls probably run. Is a one-line rule worth adding?
