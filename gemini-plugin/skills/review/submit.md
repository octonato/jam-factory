# Submit review

This procedure turns `report.md` and the last posted round into a comment for the PR author. The `review` skill runs it with a `factory:` run directory and the session's PR number. Read and write the run directory's files with the tools of the `jam-factory` server, as the extension root's `skills/review/review.md` says.

`{pr}` is the PR number the `review` skill passes. Use it in steps 3 and 4. Do not take the PR number from the report's `pr`.

If `{run directory}/submit.md` exists, use it as it is. Skip steps 1 and 2, and go to step 3.

## 1. Pick the findings

Read `{run directory}/report.md`. Take every `must-fix` and `should-fix` finding under **Findings**.

Take at most 10 `nit` findings. When there are more, keep the 10 that matter most to the PR author.

## 2. Write the comment

Write `{run directory}/submit.md`.

The file holds only the findings, their severity and their evidence.
Leave out:

- a title, an intro, or a summary
- the names of the agents or skills that ran
- the `source` field
- strengths, praise, or what is solid
- counts, severity totals, or an action plan
- the finding IDs and the **Dropped** and **Open questions** sections
- fixes, suggested changes, or ` ```suggestion ` blocks

Write the `must-fix` findings first, then the `should-fix` findings, then the `nit` findings. Write each one in this shape:

```markdown
**[<severity>]**
<short title>

`<full path from the repository root>:<line>`

<what is wrong, in one or two sentences>

<why it is a problem: the failure it causes or the rule it breaks>

<the evidence: the code or output that shows the problem, for must-fix and should-fix only>
```

Point out the problem only. Do not say how to fix it.
Separate findings with a blank line.
Write for the PR author. Follow the "How to write" rules in my GEMINI.md.
Give a file's full path the first time you mention it. After that, give the file name and line. These rules override the citing rules in my GEMINI.md.

Write no `**[question]**` block. Only step 4 writes them.

If step 1 picks no finding, write no file and go to step 3.

## 3. Drop the findings already on the PR

Run this command with the report's `repo` and `{pr}`, with `outside the sandbox after obtaining approval`:

```
<extension-root>/skills/review/fetch-comments.sh <repo> {pr}
```

It prints every PR comment, review body and inline review comment, from any author.
If it fails, show me the error and stop.

Run it even when `{run directory}/submit.md` does not exist. Step 4 uses its output.
If the file does not exist, skip the rest of this step and go to step 4.

Remove a finding from `{run directory}/submit.md` when a comment already reports the same problem in the same code.
A comment from our own posted reviews counts too.
Match on the problem, not on the wording.
A comment on the same line about a different problem is not a match.
When you are unsure, keep the finding and tell me about the doubt.
A `**[question]**` block is not a finding. Keep it.

List the removed findings for me. For each one, give its title and the link of the comment that covers it.

If you removed at least one finding, make `(duplicates removed)` the first line of `submit.md`, followed by a blank line. Add it only once.

If no finding is left, delete nothing and go on to step 4.

## 4. Ask about our open findings

A posted round is a round of the session whose `round-K/submitted.md` exists. Jam Board writes that file when it posts the round's comment.

The run directory is `round-N/` in its session. Call `list_files` for that session. Take the highest `K` below `N` for which it lists `round-K/submitted.md`. If there is none, go to the last paragraph of this step.

Read `round-K/submitted.md` with `read_file`. Its `posted` field holds the time Jam Board posted the round. Its body is everything after the `## Body` line.
Our findings are the `**[must-fix]**`, `**[should-fix]**` and `**[nit]**` blocks of the body, each with its title, location and problem.
Skip each `**[question]**` block. A finding is asked about only once.

Take the PR author's login from `gh pr view {pr} --json author`.

A reply is a PR comment, an inline comment or a review body by the PR author, created after the `posted` time.
Take the replies from the output of step 3. Each header line of that output ends with the comment's time.

Check each of our findings:

- **Addressed**: read the code at HEAD where the finding points, and wherever that code moved. If the problem no longer exists, skip the finding.
- **Answered**: if a reply covers the finding, skip it. Match on content: a quote of the finding, its file and line, or its problem. Do not match on wording alone. When you are unsure, treat the finding as answered and tell me about the doubt.
- **Open**: otherwise, the finding gets a question.

Write one question block per open finding into `{run directory}/submit.md`, before its first finding. Create the file when it does not exist.
Skip an open finding when the file already holds a question block with its title and location.
When the first line is `(duplicates removed)`, keep that line and its blank line first.
Separate blocks with a blank line. Write each question block in this shape:

```markdown
**[question]**
<the finding's short title, as posted>

`<the location, as posted>`

This is unchanged and has no reply. Was it an oversight, or a deliberate choice?
```

List the open findings for me, each with its title. List the answered findings, each with the link of its reply.

If `submit.md` holds no question and no finding, delete it with `delete_file` when it exists, and tell me the round has nothing to post. Otherwise give me the path of the file, the number of questions and the number of findings.
