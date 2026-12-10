# Deferred: session-20261210-1821-a09016b

### E1: Verify the new skill frontmatter with host loaders
- round: 1 (Q1)
- location: claude-plugin/skills/finalize-session/SKILL.md:4; codex-plugin/skills/finalize-session/SKILL.md:3; gemini-plugin/skills/finalize-session/SKILL.md:3; antigravity-plugin/skills/finalize-session/SKILL.md:4
- issue: none

Can each host's actual loader accept the new skill frontmatter? Ruby YAML.safe_load rejects the unquoted `Finish the branch: walk` descriptions with `mapping values are not allowed in this context`. Host-loader behavior remains unverified. The unchanged resume skills share the same pattern, so the review records this as a question under the sibling-convention rule.

**Suggested fix:** Quote or fold the new descriptions to make the frontmatter valid YAML, then validate each header. Check host loading if available.
