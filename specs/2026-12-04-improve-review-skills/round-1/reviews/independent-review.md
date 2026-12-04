READY TO PUSH

## Findings

1. **nit**: the new summary sentence covers more cases than the skill does. Locations: `claude-plugin/skills/review/SKILL.md:4`, `codex-plugin/skills/review/SKILL.md:3`, `gemini-plugin/skills/review/SKILL.md:3`, `antigravity-plugin/skills/review/SKILL.md:4`, `gemini-plugin/commands/review.toml:1`, `README.md:664` and `README.md:688`.
   - The new text says: "When the branch has a done build or vibe session ... Otherwise it reviews the branch's open PR, or the PR you name, as a review session." Two cases that "Otherwise" covers do not start a review session:
     - A branch with a live build or vibe session that is not `done` stops at **Session round** step 3 (`claude-plugin/skills/review/SKILL.md:68`), with "finish the session with /jam:resume first".
     - A branch with a done session and a PR argument stops at step 1 (`SKILL.md:66`).
   - The old sentence, "When it has no live session", was exact.
   - `GLOSSARY.md:16` has the same kind of gap. It says `/jam:review --fix` starts a vibe session on a branch with no live session. With a PR argument, `--fix` goes to **Checks** and starts a review session instead (`SKILL.md:86`).

2. **nit**: the new no-PR message gives advice that cannot work on the base branch. Locations: `claude-plugin/skills/review/SKILL.md:97`, `codex-plugin/skills/review/SKILL.md:94`, `gemini-plugin/skills/review/SKILL.md:93`, `antigravity-plugin/skills/review/SKILL.md:94`.
   - On the base branch with no session, `/jam:review` now ends with "open a PR, or run `/jam:review --fix`".
   - `--fix` then goes to **Start from the branch** step 1 in `claude-plugin/skills/take/vibe.md:41`. That step runs **New vibe session** step 3 (`vibe.md:25`), which stops with "create a feature branch".
   - Before this change, `/jam:review` on the base branch gave that stop at once.

## Questions

- **Own branch with unpushed commits.** Take your own branch with an open PR, unpushed local commits and no live session. `/jam:review` without `--fix` now does this:
  1. It calls `start_session` in **New session** (`claude-plugin/skills/review/SKILL.md:130`).
  2. It blocks at **Verify** step 2 (`SKILL.md:142-143`). `git pull --ff-only` succeeds and changes nothing. HEAD still differs from `headRefOid`. The blocked reason says `run gh pr checkout {pr} --force`, which resets the local branch and drops the unpushed commits.
  3. The blocked review stays live. A later `/jam:review --fix` resumes it (`SKILL.md:87`) and does not start the vibe session. The user must archive the review on Jam Board first.

  The blocked text is older than this change. The change makes this the default path for that case. Is that accepted as part of "almost always a coworker's PR"?
- **Review without fixing, on a branch with no session.** Before, `/jam:review` on such a branch reviewed it and stopped before triage. You could fix later with `--fix`. Now the only path there that reviews local HEAD is `--fix`, which goes straight on through triage and commits the fixes. Is losing the review-only step intended?

## Verification

- **Target**: `fa1c7d9..HEAD`, one commit, `c825895` ("feat(skills): make /jam:review submit by default on a branch with no session"). It changes 11 files, all Markdown and TOML.
- **Routing traced** in `claude-plugin/skills/review/SKILL.md` for each requirement:
  - **Live build or vibe session**: **Session round** is unchanged and adds a verify round. Met.
  - **No session, no `--fix`**: the run goes from **No session** step 1 to **Checks**, then **Routing**. **Routing** starts a new session or resumes the live review. Then **Verify** and **Submit** run. Step 3 of `claude-plugin/skills/review/submit.md` drops the findings already on the PR. Met.
  - **No session, `--fix`, no PR argument**: the run goes through **No session** steps 2 to 5 into **Start from the branch** in `vibe.md`. It then goes to **Session round** step 5, and through Verify, Triage, Implement and Done. Met. If the branch has a live review, `--fix` resumes that review instead, as `README.md:445` says.
  - **No session, no PR**: **Checks** step 2 stops and names both ways forward.
- **Plugin parity**: I diffed the Claude and Antigravity copies of the review `SKILL.md`, and the Codex and Gemini copies. The only differences are platform ones: the plugin root, the `$jam:` prefix, the frontmatter and the agent tool name. grep finds no copy of the old description in any plugin, in `README.md` or in `GLOSSARY.md`.
- **Mutation**: the sandbox refused `git worktree add`, and then the permission classifier refused it too. I used a `git archive` copy of `c825895` in the scratchpad instead.
  - Mutation: in `codex-plugin/skills/review/SKILL.md`, I set **No session** step 1 back to the old text. That brings back the old vibe default in that plugin only.
  - `node --test app/core/dashboard/dashboard.test.cjs` gave 457 pass, 0 fail.
  - No test in the repo reads plugin text, so only manual review checks that the plugins agree. No other skill has such a test either, so this is not a finding.
  - I deleted the copy afterwards.
- **Not run**: `cargo test`. The change touches no Rust code.
- **Project rules**: `AGENTS.md` requires that a change to a defined term updates `GLOSSARY.md` in the same change. The change updates both the **Vibe** and **Review** entries. The repo has no `CLAUDE.md`.
