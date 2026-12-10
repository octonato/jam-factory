# Verify: 3d466686..745093f

- target: 3d466686e2659d158efab16450af20274718ab44..745093f009085a14db2c728ccbdd00e4362e8193
- repo: /Users/renato/Sources/octonato/jam-factory/finalize-session
- branch: octonato/finalize-session
- head: 745093f
- pr: none
- run: factory:octonato/jam-factory/finalize-session/session-20261210-1821-a09016b/round-1/

## Reviewers

- jam:independent-reviewer: ran because the change spans 1263 changed lines.
- superpowers:requesting-code-review: ran because the change spans 1263 changed lines.

## Findings

### F1: Reject durable feedback checkpoints before finalizing

- severity: **should-fix**
- location: claude-plugin/skills/finalize-session/SKILL.md:50
- source: **jam:independent-reviewer, superpowers:requesting-code-review**

Finalization checks the feedback journal but misses captured feedback that has not yet been attached to it. An interruption after capture leaves an eligible-looking done session, so finalization archives accepted feedback without processing it and ordinary resume no longer finds the session. The same check appears in codex-plugin/skills/finalize-session/SKILL.md:48, gemini-plugin/skills/finalize-session/SKILL.md:47 and antigravity-plugin/skills/finalize-session/SKILL.md:48.

**Evidence:** claude-plugin/skills/take/feedback.md:54 writes the complete durable snapshot to `feedback-pending.md`; line 55 installs it as `round-N/reviews/github-feedback.md`; only line 56 changes `stage`, `round` and `feedbackImport`. Stop after either of the first two steps: `stage: done`, a null `feedbackImport` and completed tasks still pass SKILL.md:50, after which lines 86–90 archive the session. claude-plugin/skills/resume/SKILL.md:39 already detects both file checkpoints independently of the journal, and app/store/src/sessions.rs:363 excludes archived sessions from ordinary listing.

**Suggested fix:** List the session's files during the live-session checks in all four ports. Reject `feedback-pending.md` and `round-{session.round + 1}/reviews/github-feedback.md`, as well as a non-null `feedbackImport`, and direct the user to resume before the deferred walk or archive.

## Dropped

## Open questions

- Q1: Can each host's actual loader accept the new skill frontmatter? Ruby `YAML.safe_load` rejects the unquoted `Finish the branch: walk` descriptions at claude-plugin/skills/finalize-session/SKILL.md:4, codex-plugin/skills/finalize-session/SKILL.md:3, gemini-plugin/skills/finalize-session/SKILL.md:3 and antigravity-plugin/skills/finalize-session/SKILL.md:4 with `mapping values are not allowed in this context`. Host-loader behavior remains unverified. This stays a question under finding rule 3: resume/SKILL.md:4 and the corresponding codex-plugin/skills/resume/SKILL.md:3, gemini-plugin/skills/resume/SKILL.md:3 and antigravity-plugin/skills/resume/SKILL.md:4 use the same unquoted-colon convention and fail the same parser. Quoting or folding the new descriptions would remove the parser failure.
