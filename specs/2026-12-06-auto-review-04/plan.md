# Follow-up Review Round Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** A later round of a review session asks the PR author about each finding of the last posted round that is neither addressed nor answered, once. A new `--full` flag lets a later round review the whole PR.

**Architecture:** The change is skill prose plus one shell script, in the review skill of each of the four plugins. `fetch-comments.sh` prints comment times. `submit.md` gains the step **Ask about our open findings**. The review `SKILL.md` gains `--full` and counts questions in **Submit** and **Done**. Jam Board does not change.

**Tech Stack:** Markdown skill files, Bash, `gh api` with `--jq`.

**Spec:** `factory:octonato/jam-factory/auto-review/session-20261206-2124-3678e3d/spec.md`. Read it with the `jam-factory` `read_file` tool (org `octonato`, repo `jam-factory`, branch `auto-review`, session `session-20261206-2124-3678e3d`, path `spec.md`).

## Global Constraints

- Every change goes into all four plugins: `claude-plugin`, `codex-plugin`, `gemini-plugin` and `antigravity-plugin`. Each copy keeps its own platform wording: the plugin or extension root, the sandbox flag, the agent tool names and the command prefix (`/jam:` or `$jam:`). After each task, `diff -r` between `claude-plugin/skills/review` and each other copy shows only the platform differences that existed before.
- Prose follows the "How to write" rules: short sentences, plain words, active voice, one term per concept.
- The question block is exactly:

  ```markdown
  **[question]**
  <the finding's short title, as posted>

  `<the location, as posted>`

  This is unchanged and has no reply. Was it an oversight, or a deliberate choice?
  ```

- The flag is `--full`. Terms used in prose: **posted round**, **our findings**, **reply**, as the spec's **Terms** section defines them.
- No change under `app/`.

## Review Focus

- A posted round's body that starts with `🤖 says...` and holds `**[question]**` blocks from an earlier follow-up: the new step must take only the severity blocks as findings. Task 2 states this in the step text.
- A reply by someone other than the PR author: it does not answer a finding. Task 2 names the PR author's login as the filter.
- A round that drops every new finding in step 3 but has a question: `submit.md` must hold the question and survive. Task 2 rewrites step 3's early stop.
- A resume with an existing `submit.md`: the new step must not add questions twice. Task 2 extends the resume rule to skip the new step.
- `--full` with a commit hash, or on a build or vibe session: the skill stops before it changes any file. Task 3 places both checks.

---

### Task 1: Print comment times in `fetch-comments.sh`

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

### Task 2: Ask about our open findings in `submit.md`

**Files:**
- Modify: `claude-plugin/skills/review/submit.md`
- Modify: `codex-plugin/skills/review/submit.md`
- Modify: `gemini-plugin/skills/review/submit.md`
- Modify: `antigravity-plugin/skills/review/submit.md`

**Interfaces:**
- Consumes: the timed header lines from Task 1. `round-K/submitted.md` as `skills/take/state.md` defines it: fields `pr`, `review`, `url`, `posted`, and the body after `## Body`.
- Produces: `submit.md` may hold `**[question]**` blocks before the findings. Task 3's **Submit** and **Done** count them. A round with no question and no finding leaves no `submit.md`.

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
  5. Write one question block per open finding, in the exact form from **Global Constraints**, before the first finding of `submit.md`. Create the file when it does not exist. Keep a first line `(duplicates removed)` and its blank line first. Separate blocks with a blank line.
  6. List the open findings for me by title. List the answered findings with the link of the reply.
  7. When `submit.md` holds no question and no finding, delete it with `delete_file` and tell me the round has nothing to post. Otherwise give me the path, the number of questions and the number of findings.
- [ ] **Step 6:** Apply the same edits to the codex, gemini and antigravity copies. Keep their platform lines (plugin root, sandbox flag, `AGENTS.md` or `GEMINI.md`).
- [ ] **Step 7:** Run `diff` between the claude copy and each other copy. Expected: only the platform lines that differed before this task.
- [ ] **Step 8:** Walk the spec's **How to check** cases against the new text and confirm each has one outcome: no posted round; finding fixed at HEAD; finding with an author reply after `posted`; finding unchanged and unanswered; finding asked in round 2 and open in round 3; round 2 never posted; no new finding and one question; no new finding and no question.

### Task 3: `--full`, and questions in **Submit** and **Done**

**Files:**
- Modify: `claude-plugin/skills/review/SKILL.md` (frontmatter `description` and `argument-hint`, **Arguments**, **Session round**, **Verify** step 3, **Submit** step 2, **Done**)
- Modify: `codex-plugin/skills/review/SKILL.md`
- Modify: `gemini-plugin/skills/review/SKILL.md`
- Modify: `antigravity-plugin/skills/review/SKILL.md`
- Modify: `gemini-plugin/commands/review.toml` (`description`)
- Modify: `codex-plugin/skills/review/agents/openai.yaml` only if it repeats the description

**Interfaces:**
- Consumes: Task 2's outcome. `submit.md` holds questions and findings, or does not exist when the round has nothing to post.

- [ ] **Step 1: Frontmatter.** Add to the `description`: "Add --full to review the whole PR on a later round of a review session." Add `--full` to `argument-hint`, which only the claude copy has: `"[-a|--autonomously | -i|--interactive] [--fix] [--full] [PR number or URL | commit hash]"`. Also add one sentence to the description: "A later round asks the PR author about the last posted round's findings that are neither addressed nor answered."
- [ ] **Step 2: Arguments.** Add the flag `--full`: a later round of a review session reviews the whole PR. Add: if I pass `--full` and a commit hash, tell me they conflict and stop.
- [ ] **Step 3: Session round.** Add a new step 1, before today's step 1: if I passed `--full`, tell me that `--full` applies only to review sessions and stop. Renumber the steps and every reference to them in the file (for example "Go to step 7", "go to step 8", "**Session round** step 5" in **No session**).
- [ ] **Step 4: Verify step 3.** In the case **No commit hash, and `round` is above `0`**, put first: with `--full`, the scope is the whole PR; tell me in one line that `--full` asked for it. The existing range rule follows as the case without `--full`. Add: `--full` on round 0 changes nothing.
- [ ] **Step 5: Submit step 2.** The session goes to `done` when `submit.md` holds no question and no finding, including when `submit.md` was not written. Replace the wording about "picks no finding" and "drops every finding" with this.
- [ ] **Step 6: Done.** Show the number of questions and the number of findings in `submit.md`, or that the round has nothing to post.
- [ ] **Step 7:** Apply the same edits to the codex, gemini and antigravity copies with their platform wording. Copy the new gemini `description` into `gemini-plugin/commands/review.toml`.
- [ ] **Step 8:** Run `diff` between the claude copy and each other copy. Expected: only the platform lines that differed before this task. Run `grep -n "step [0-9]" claude-plugin/skills/review/SKILL.md` and check each reference points to the right step after the renumbering.

### Task 4: Docs

**Files:**
- Modify: `README.md` (**Review sessions** at about line 450-496, the command tables at about lines 674 and 698)
- Modify: `GLOSSARY.md:64` (after **Submit**)

**Interfaces:**
- Consumes: the behaviour of Tasks 2 and 3.

- [ ] **Step 1: README, Review sessions.** In the paragraph that starts "The first round reviews the whole PR.", add: a later round asks the PR author about each finding of the last posted round that is neither addressed nor answered, once. It says nothing about the findings the author addressed or answered. `--full` reviews the whole PR on a later round. Add the row `/jam:review --full` to the calls table: "Runs a later round over the whole PR. It does not take a commit hash, and it works only on review sessions."
- [ ] **Step 2: README, command tables.** Add `--full` to the `/jam:review` rows at about lines 674 and 698, in the words of the new `description`.
- [ ] **Step 3: GLOSSARY.** After **Submit**, add: `**Follow-up question**: A question in a review round's comment about a finding of the last posted round that the PR author neither addressed nor answered. The factory asks it once.`
- [ ] **Step 4:** Run `grep -n "\-\-full" README.md` and confirm the flag appears in **Review sessions** and both command tables.
