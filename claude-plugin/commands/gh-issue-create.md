---
disable-model-invocation: true
description: Draft a GitHub issue from a natural language description. Saves the draft to a file and gives a link that opens GitHub's new-issue form, filled with it. Never submits the issue.
argument-hint: <description of the issue>
model: sonnet
---

## User Input

```text
$ARGUMENTS
```

You **MUST** consider the user input before proceeding (if not empty).

## Instructions

`draft.sh` stands for `${CLAUDE_PLUGIN_ROOT}/scripts/draft.sh`.

1. Read relevant source files if the user references specific code, components, or behavior — enough to write a precise issue.

2. Get the Git remote URL by running:
   ```
   git remote get-url upstream
   ```
   When there is no `upstream` remote, use `origin` instead.
   Extract the GitHub `owner/repo` from the URL (e.g. `octonato/jam-factory` from `https://github.com/octonato/jam-factory.git`).

   > [!CAUTION]
   > ONLY PROCEED IF THE REMOTE IS A GITHUB URL. If not, stop and inform the user.

3. Issues should inform and create awareness. The description should not explain or dictate how to fix the issue — it should only describe what needs to be done at a high level.

4. Draft the issue **title** and **body**:
   - Title: concise, under 80 characters, action-oriented (e.g. "Move session tracking to Consumer for at-least-once guarantees")
   - Body structure:
     ```markdown
     What is wrong or missing, and why it matters.
     ```

5. Save the draft to a file:
   - Run `draft.sh dir`. It prints the path of the drafts folder. If it fails, show its message and stop.
   - Write the draft to `issue-{short-title}.md` in that folder. `{short-title}` is the title in kebab-case, at most five words.
   - When another issue's draft has that name, add a numeric suffix (e.g. `issue-{short-title}-2.md`). Never overwrite another issue's draft.
   - The first line is the title, and the body follows a blank line:
     ```markdown
     # {title}

     {body}
     ```
   - Write the draft nowhere else. Never write it at the repo root or in `.nogit/`, and never give it only in chat.

6. Build the link:
   - Run `draft.sh issue {owner/repo} "{file}"`, with the `owner/repo` from step 2 and the path of the draft file. It prints the link. If it fails, show its message and the path of the file, and stop.
   - Build the link only with `draft.sh`. Never encode a link by hand.

7. When the script printed `body left out`, tell the user to paste the body from the file. End with the path of the file and the link, each on its own line.

8. When the user asks for changes, edit the same file, run the script again and give the new link.

   > [!CAUTION]
   > NEVER submit the issue, open a PR or push. The user will review and submit from the browser.
   > UNDER NO CIRCUMSTANCES EVER CREATE ISSUES IN REPOSITORIES THAT DO NOT MATCH THE REMOTE URL.
