## Review: dev journal (ce1d6b0..f8a9248, 8 commits)

I reviewed everything in one pass: the Rust store and MCP code, the README and glossary, and the skills of all four plugins. I checked out nothing and changed nothing in the checkout. I ran the store and MCP tests and clippy with a separate target dir under the scratchpad: 313 tests pass, and `clippy -D warnings` reports nothing.

### Strengths

- **Module split.** `day.rs` holds paths and links. `markers.rs` finds, replaces and validates blocks. `deferred.rs` parses `deferred.md` and builds issue URLs. `render.rs` is pure Markdown. `mod.rs` runs the write: it reads each file once, edits in memory and writes once.
- **Concurrency.** An org-level `flock` serializes the read-modify-write, and each file is written with an atomic rename. A cross-thread test covers this. The broken-marker test takes a snapshot to prove that a failed write changes no file.
- **Idempotent blocks.** Each block is rebuilt from `journal.json`. Text outside the markers survives, and tests cover it, including text between blocks and a file with no newline at the end.
- **Marker injection.** `one_line`/`without_comments` strips markers in a loop, and the tests include nested `<!<!----` input.
- **Issue URLs.** The body is cut to the URL budget at a char boundary, and a test covers it.
- **Skills.** All four plugins carry the same changes and the same rule that a failed write never stops the skill.
- **Tests** cover month boundaries, recreating a deleted day, an unknown session (no folder is created), and `bad_config`.

### Issues

#### Critical (Must Fix)
None.

#### Important (Should Fix)

**1. The nav line's links render as plain text in CommonMark viewers.**
- Where: `app/store/src/journal/day.rs:168` (`nav_line` puts `<!-- jam:nav -->` first on the line), matched by `app/store/src/journal/markers.rs:145`.
- What's wrong: CommonMark HTML-block rule 2 starts a raw HTML block at a line that begins with `<!--`. The block ends on the line that holds `-->`, and that whole line passes through as raw HTML.
- Evidence: I fed a generated header to markdown-it (commonmark preset). It returned `<!-- jam:nav -->[← 2026-12-13](2026-12-13-acme-agent.md) · [dev journal](2026-12-15-acme-dev.md)` with no `<a>` tags. A browser shows that as the literal bracket text.
- Who it hits: GitHub (cmark-gfm) and VS Code (markdown-it) follow this rule. That breaks the claim in `README.md:780` that "GitHub and the VS Code preview follow them". Obsidian's reading view probably follows the same rule. Check it by hand.
- Why it matters: the nav line is the only cross-day and cross-journal link. The requirement "the journals link to each other and across days" depends on it.
- Fix: put the marker at the end of the line, `[← …](…) · [dev journal](…) <!-- jam:nav -->`, as the dev line already does. Match it with `ends_with` in `replace_nav`. I checked this variant with markdown-it: it renders `<a>` links and hides the comment.

**2. A second review round on the same day replaces the first round's dev entry.**
- Where: `app/store/src/journal/markers.rs:124` (`upsert_dev_line` keys on the session id only), driven by `claude-plugin/skills/review/SKILL.md:171`. The other three plugins have the same skill step.
- Spec: "The dev journal holds one short entry per … review round, including a round with no findings."
- Scenario:
  - Round 1 of a review session ends at 10:00 and writes "Reviewed acme/foo#17, 3 findings".
  - The coworker pushes, and `/jam:review` runs round 2 at 15:00 in the same session (Routing: stage `done` starts a new round).
  - Round 2's `journal_dev` replaces round 1's line. The test `journal_dev_twice_on_one_day_replaces_the_line` (mod.rs:1057) asserts exactly this replacement.
- Note: `README.md:750` says "one short line per finished session", so this looks like an interpretation. Confirm whether it was intended.
- Fix: key the dev line on session plus round for review rounds, for example an optional `round` argument on `journal_dev`. Keep the current replace for the finalize line, because a retried finalize should overwrite.

**3. Review-session headings contain `#`, which breaks the anchors that point at them.**
- Where: `day.rs:91` (`anchor` encodes only spaces) and `review/SKILL.md:136`, which sets the title to `Review of {owner/name}#{pr}`.
- What's wrong: every review session gets the heading `foo · b · Review of acme/foo#17`. The stub and `[agent log]` links then end in `…Review%20of%20acme/foo#17`, a fragment that holds a second raw `#` (markdown-it keeps it raw in the href). RFC 3986 does not allow `#` inside a fragment.
- Effect: Obsidian reads `#` in a subpath as a heading-chain separator, so it looks for heading `…acme/foo` and then a subheading `17`. The file opens but does not jump to the block. This hits every review session, and any agent title with `#`. I could not run Obsidian here.
- Fix: in `render::heading`, strip `#` and Obsidian's other reserved characters (`^ | [ ]`) from the title, so the heading and its anchor agree. Optionally also change the review title to `Review of {owner/name} PR {pr}`.

#### Minor (Nice to Have)

- **A broken or nav-less previous day blocks all later days.** `mod.rs:376` (`link_next`) runs `read_journal`, which validates every block of the previous day's file, before it replaces only its nav line. A stray marker edit in, say, the 12-13 file makes every write of any session in the org fail on every later day, until someone fixes it. The broken-marker test shows this for 2027-01-04. `replace_nav` (markers.rs:142) does the same when the previous day has no nav line. This is a design question, since the README documents `bad_journal`. Consider skipping the nav update instead of failing the write.
- **Tool description.** `app/mcp/src/tools.rs:589` says the tool updates the block "in today's agent journal". A later-day write updates the start day's block and adds a stub today. `state.md` words this correctly.
- **Midnight race in a test helper.** `today_journal` (tools.rs:931) reads `Local::now()` after the tool call. The MCP tests can fail if they run across midnight.
- **Duplicate headings.** Archive a review session and restart it for the same PR on the same day, and two blocks share one heading. Every anchor then lands on the first block.
- **README overstates GitHub and VS Code support.** `README.md:780` says those viewers follow the links. The `#Heading%20Text` anchors use Obsidian's format, not GitHub's slug format, so those viewers open the file but do not jump to the block. Reword this together with issue 1.

### Declined to judge
- `/jam:review` on a build or vibe session (Session round, without `--fix`) writes nothing when the round ends. The README scopes "review round ends" to review sessions, and triage writes the block later.
- `--fix` review sessions write one dev line, with the last round's count. The per-round question is covered by issue 2.
- Obsidian may also normalize other title characters (`:`, `%`, `^`). I could not check Obsidian's internals, so I report only `#`.
- An editor saving the file between the MCP's read and its write would lose the editor's change. A lock cannot cover an outside editor.
- A crash between `journal.write()` and `write_state()` (mod.rs:233-234) drops the newest bullets on the next rebuild. This is a rare failure path.
- Recreating a deleted middle day leaves the next day's `prev` link stale. This is a rare edge.
- Agent-supplied strings can carry stray Markdown: titles starting with `#` or `<tag>`, URLs with spaces or `)`. The effect is cosmetic, and the input comes from the agent.
- A very long title can push the issue URL past 8000 bytes, because only the body is trimmed. Realistic titles stay short.
- `journalDay` has no reader yet. That is not a bug.
- The glossary has no entry for "nav line" or "dev line". AGENTS.md leaves it a judgment call whether these are domain terms.

### Recommendations
- Add a rendering test: run a generated day file through a CommonMark parser, or at least assert that no non-block line starts with `<!--`.
- Add a render test with a `#` in the title.
- After the fixes, open a vault in Obsidian once and click a nav link, a stub link and an `[agent log]` link.

### Assessment

**Ready to merge?** With fixes

**Reasoning:** The store is solid: locking, atomic writes, block rebuilds that preserve outside text, and good tests. But three things in the change fail the vision: the nav line does not render as links in CommonMark viewers, a same-day review round erases the previous round's dev entry, and review-session anchors carry a raw `#`.
