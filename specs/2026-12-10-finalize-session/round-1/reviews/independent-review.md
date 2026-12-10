# NEEDS WORK

## Findings

- **should-fix — Reject durable feedback checkpoints before finalizing.** `claude-plugin/skills/finalize-session/SKILL.md:50` and the corresponding live-session checks in `codex-plugin/skills/finalize-session/SKILL.md:48`, `gemini-plugin/skills/finalize-session/SKILL.md:47` and `antigravity-plugin/skills/finalize-session/SKILL.md:48` check only `feedbackImport`, not pending capture files. **Evidence:** interrupt `skills/take/feedback.md` after Capture and attach step 1 or 2, before step 3 updates the journal. The session still has `stage: done`, null/missing `feedbackImport` and no open tasks, but holds a complete `feedback-pending.md` or `round-{round + 1}/reviews/github-feedback.md`. Finalization accepts it and archives the session without processing the captured feedback; ordinary resume can no longer find that live session. The existing take/resume preflights explicitly recognize both file checkpoints. Add the same check before the deferred walk and archive in all four ports.

## Questions

- **New skill frontmatter fails YAML parsing.** The unquoted `description` contains `Finish the branch: walk`, making `claude-plugin/skills/finalize-session/SKILL.md:4`, `codex-plugin/skills/finalize-session/SKILL.md:3`, `gemini-plugin/skills/finalize-session/SKILL.md:3` and `antigravity-plugin/skills/finalize-session/SKILL.md:4` invalid YAML. Running Ruby `YAML.safe_load` on each frontmatter returned `mapping values are not allowed in this context`; all four take frontmatters parsed successfully. Can the actual host loaders accept these new skills? The unchanged resume siblings share this malformed pattern, so this is recorded here under the supplied sibling rule rather than as an independent finding. Quoting or folding the new descriptions would remove the parser failure.

## Verification

- Reviewed the full diff and surrounding state, archive, access-control and resume code for `3d466686e2659d158efab16450af20274718ab44..745093f009085a14db2c728ccbdd00e4362e8193`.
- Ran `cargo test -p jam-factory-mcp tools::tests::commit_session -- --nocapture`: 3 passed, including refusal of unconfigured worktrees. No test assertions were weakened in the diff.
- Ran Ruby YAML parsing on the four new skill frontmatters and four take siblings, with the results above. End-to-end skill execution was not run.
- Parent reported successful full Rust tests, formatting and clippy, plus 523 dashboard tests on Node 22.
- A required throwaway mutation check could not start: worktree creation was denied by the sandbox, and its escalation request was aborted. No mutation was applied.
- No code or checkout changes were made. Scope and glossary updates match the requested feature.
