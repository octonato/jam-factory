# Tasks: session-20261206-2124-3678e3d

### T1: Print comment times in `fetch-comments.sh`
- source: plan task 1
- status: done
- commit: .@2e57782

**Files:**
- Modify: `claude-plugin/skills/review/fetch-comments.sh:15-22`
- Modify: `codex-plugin/skills/review/fetch-comments.sh`
- Modify: `gemini-plugin/skills/review/fetch-comments.sh`
- Modify: `antigravity-plugin/skills/review/fetch-comments.sh`

**Interfaces:**
- Produces: each header line ends with ` at <time>`. Issue comments: `## comment by <login> at <created_at>`. Reviews: `## review by <login> (<state>) at <submitted_at>`. Inline comments: `## inline comment by <login> on <path>:<line> at <created_at>`. Everything else in the output is unchanged.

- [ ] **Step 1:** In each `--jq` filter, append ` at \(.created_at)` to the issue and inline comment headers, and ` at \(.submitted_at)` to the review header. All four copies are identical: copy the claude file over the other three after the edit if they were identical before (check with `diff` first).
- [ ] **Step 2:** Run `bash -n` on each of the four scripts. Expected: no output, exit 0.
- [ ] **Step 3:** Run `claude-plugin/skills/review/fetch-comments.sh . 1` from the worktree only if `gh auth status` succeeds and the repository has a PR with comments; otherwise skip and say so. Expected: header lines end with an ISO-8601 time.

Global constraints: every change goes into all four plugins (`claude-plugin`, `codex-plugin`, `gemini-plugin`, `antigravity-plugin`), each keeping its own platform wording. No change under `app/`.

### T2: Ask about our open findings in `submit.md`
- source: plan task 2
- status: done
- commit: .@be0680f

Spec: `factory:octonato/jam-factory/auto-review/session-20261206-2124-3678e3d/spec.md`. Read it with the `jam-factory` `read_file` tool (org `octonato`, repo `jam-factory`, branch `auto-review`, session `session-20261206-2124-3678e3d`, path `spec.md`). Section 2 and 3 apply.

**Files:**
- Modify: `claude-plugin/skills/review/submit.md`
- Modify: `codex-plugin/skills/review/submit.md`
- Modify: `gemini-plugin/skills/review/submit.md`
- Modify: `antigravity-plugin/skills/review/submit.md`

**Interfaces:**
- Consumes: the timed header lines of `fetch-comments.sh` (`## comment by <login> at <created_at>`, `## review by <login> (<state>) at <submitted_at>`, `## inline comment by <login> on <path>:<line> at <created_at>`). `round-K/submitted.md` as `skills/take/state.md` defines it: fields `pr`, `review`, `url`, `posted`, and the body after `## Body`.
- Produces: `submit.md` may hold `**[question]**` blocks before the findings. The review `SKILL.md` **Submit** and **Done** count them. A round with no question and no finding leaves no `submit.md`.

The question block is exactly:

```markdown
**[question]**
<the finding's short title, as posted>

`<the location, as posted>`

This is unchanged and has no reply. Was it an oversight, or a deliberate choice?
```

- [ ] **Step 1: Intro.** Say the procedure turns `report.md` and the last posted round into a comment for the PR author.
- [ ] **Step 2: Resume rule.** "If `{run directory}/submit.md` exists, use it as it is." now skips steps 1, 2, 3 and the new step 4, and goes to the final report. Today it skips only steps 1 and 2: change it so step 3 and step 4 do not run again on a resume.
- [ ] **Step 3: Step 2 changes.**
  - Steps 1 and 2 write no `**[question]**` block. Only step 4 writes them.
  - Replace "If step 1 picks no finding, write no file. Tell me there are no findings and stop." with: write no file and go to step 3.
- [ ] **Step 4: Step 3 changes.**
  - Step 3 always runs the fetch. It removes findings only when `submit.md` exists.
  - Keep the removal rule as it is: a new finding that any PR comment reports is dropped, our posted reviews included.
  - Replace "If no finding is left, tell me the PR comments already cover every finding and stop." with: go on to step 4.
  - Move the closing line "Give me the path of the file and the number of findings left." to the end of the new step 4.
- [ ] **Step 5: New step 4, `## 4. Ask about our open findings`.** Write it from section 2 of the spec, items 1 to 6, in this order:
  1. Find the latest posted round: the highest `K` below the current round whose `round-K/submitted.md` the `jam-factory` `list_files` tool lists. None: skip to the end of the step.
  2. Read `round-K/submitted.md` with `read_file`. Our findings are its body's `**[must-fix]**`, `**[should-fix]**` and `**[nit]**` blocks, each with title, location and problem. Skip `**[question]**` blocks: a finding is asked about only once.
  3. Take the PR author's login from `gh pr view {pr} --json author`.
  4. For each finding: **addressed** (read the code at HEAD where it points, and where that code moved; the problem is gone) → skip. **Answered** (a reply by the PR author in the step 3 output, with a time after `posted`, covers it; match on a quote, the file and line, or the problem, not on wording alone; unsure counts as answered and is reported to me) → skip. Otherwise **open**.
  5. Write one question block per open finding, in the exact form above, before the first finding of `submit.md`. Create the file when it does not exist. Keep a first line `(duplicates removed)` and its blank line first. Separate blocks with a blank line.
  6. List the open findings for me by title. List the answered findings with the link of the reply.
  7. When `submit.md` holds no question and no finding, delete it with `delete_file` and tell me the round has nothing to post. Otherwise give me the path, the number of questions and the number of findings.
- [ ] **Step 6:** Apply the same edits to the codex, gemini and antigravity copies. Keep their platform lines (plugin root, sandbox flag, `AGENTS.md` or `GEMINI.md`).
- [ ] **Step 7:** Run `diff` between the claude copy and each other copy. Expected: only the platform lines that differed before this task.
- [ ] **Step 8:** Walk the spec's **How to check** cases against the new text and confirm each has one outcome: no posted round; finding fixed at HEAD; finding with an author reply after `posted`; finding unchanged and unanswered; finding asked in round 2 and open in round 3; round 2 never posted; no new finding and one question; no new finding and no question.

Terms: **posted round** (a round whose `round-N/submitted.md` exists), **our findings** (the severity blocks in a posted round's body), **reply** (a PR comment, inline comment or review body by the PR author, created after the posted round's `posted` time). Prose follows short sentences, plain words, active voice, one term per concept.

### T3: `--full`, and questions in **Submit** and **Done**
- source: plan task 3
- status: done
- commit: .@0b91d92

Spec: `factory:octonato/jam-factory/auto-review/session-20261206-2124-3678e3d/spec.md`, sections 1, 5 and 6. Read it with the `jam-factory` `read_file` tool (org `octonato`, repo `jam-factory`, branch `auto-review`, session `session-20261206-2124-3678e3d`, path `spec.md`).

**Files:**
- Modify: `claude-plugin/skills/review/SKILL.md` (frontmatter `description` and `argument-hint`, **Arguments**, **Session round**, **Verify** step 3, **Submit** step 2, **Done**)
- Modify: `codex-plugin/skills/review/SKILL.md`
- Modify: `gemini-plugin/skills/review/SKILL.md`
- Modify: `antigravity-plugin/skills/review/SKILL.md`
- Modify: `gemini-plugin/commands/review.toml` (`description`)
- Modify: `codex-plugin/skills/review/agents/openai.yaml` only if it repeats the description

**Interfaces:**
- Consumes: `submit.md` holds `**[question]**` blocks and findings, or does not exist when the round has nothing to post.

- [ ] **Step 1: Frontmatter.** Add to the `description`: "Add --full to review the whole PR on a later round of a review session." Add `--full` to `argument-hint`, which only the claude copy has: `"[-a|--autonomously | -i|--interactive] [--fix] [--full] [PR number or URL | commit hash]"`. Also add one sentence to the description: "A later round asks the PR author about the last posted round's findings that are neither addressed nor answered."
- [ ] **Step 2: Arguments.** Add the flag `--full`: a later round of a review session reviews the whole PR. Add: if I pass `--full` and a commit hash, tell me they conflict and stop.
- [ ] **Step 3: Session round.** Add a new step 1, before today's step 1: if I passed `--full`, tell me that `--full` applies only to review sessions and stop. Renumber the steps and every reference to them in the file (for example "Go to step 7", "go to step 8", "**Session round** step 5" in **No session**).
- [ ] **Step 4: Verify step 3.** In the case **No commit hash, and `round` is above `0`**, put first: with `--full`, the scope is the whole PR; tell me in one line that `--full` asked for it. The existing range rule follows as the case without `--full`. Add: `--full` on round 0 changes nothing.
- [ ] **Step 5: Submit step 2.** The session goes to `done` when `submit.md` holds no question and no finding, including when `submit.md` was not written. Replace the wording about "picks no finding" and "drops every finding" with this.
- [ ] **Step 6: Done.** Show the number of questions and the number of findings in `submit.md`, or that the round has nothing to post.
- [ ] **Step 7:** Apply the same edits to the codex, gemini and antigravity copies with their platform wording. Copy the new gemini `description` into `gemini-plugin/commands/review.toml`.
- [ ] **Step 8:** Run `diff` between the claude copy and each other copy. Expected: only the platform lines that differed before this task. Run `grep -n "step [0-9]" claude-plugin/skills/review/SKILL.md` and check each reference points to the right step after the renumbering.

### T4: Docs
- source: plan task 4
- status: done
- commit: .@df7dcf9

**Files:**
- Modify: `README.md` (**Review sessions** at about line 450-496, the command tables at about lines 674 and 698)
- Modify: `GLOSSARY.md:64` (after **Submit**)

**Interfaces:**
- Consumes: a later round of a review session asks the PR author about each finding of the last posted round that is neither addressed nor answered, once, in `**[question]**` blocks of `submit.md`. `--full` makes a later round of a review session review the whole PR; it conflicts with a commit hash and stops on build or vibe sessions.

- [ ] **Step 1: README, Review sessions.** In the paragraph that starts "The first round reviews the whole PR.", add: a later round asks the PR author about each finding of the last posted round that is neither addressed nor answered, once. It says nothing about the findings the author addressed or answered. `--full` reviews the whole PR on a later round. Add the row `/jam:review --full` to the calls table: "Runs a later round over the whole PR. It does not take a commit hash, and it works only on review sessions."
- [ ] **Step 2: README, command tables.** Add `--full` to the `/jam:review` rows at about lines 674 and 698, in the words of the new `description` of `claude-plugin/skills/review/SKILL.md`.
- [ ] **Step 3: GLOSSARY.** After **Submit**, add: `**Follow-up question**: A question in a review round's comment about a finding of the last posted round that the PR author neither addressed nor answered. The factory asks it once.`
- [ ] **Step 4:** Run `grep -n "\-\-full" README.md` and confirm the flag appears in **Review sessions** and both command tables.

### T5: A resumed Submit skips the duplicate filter and the follow-up questions
- source: round 1 F1
- status: done
- commit: .@24e55e4

**Problem:** An existing `submit.md` in the run directory now makes Submit skip steps 1 to 4. At base it skipped only steps 1 and 2, and re-ran the duplicate filter of step 3. Step 2 writes that file before steps 3 and 4 run, so a resume after any stop between them (for example a failed `fetch-comments.sh`, an interruption, or a failed `gh pr view --json author`) skips both steps and gives no sign. The comment then keeps findings other PR comments already report, and lacks the follow-up questions. Once that round is posted, the next round reads it as the last posted round, so the open finding is never asked about.

**Location:** `claude-plugin/skills/review/submit.md:7`, and the same line in `codex-plugin/skills/review/submit.md`, `gemini-plugin/skills/review/submit.md` and `antigravity-plugin/skills/review/submit.md`.

**Suggested fix:** On an existing file, resume at step 3. Step 3 is already safe to re-run, because it adds the `(duplicates removed)` marker only once. Make step 4 skip an open finding that already has a question block in the file, so a re-run adds no question twice. Apply the change to all four plugins, keeping each copy's platform wording. Check with `diff` that the copies differ only in their existing platform lines.
