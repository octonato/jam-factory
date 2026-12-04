# Request: session-20261204-1551-6cedcc1

- source: description

skill /jam:feedback should also accept input from the prompt. It's common to fetch feedback from github but get some instructions from the user as well

## Clarifications

- Q: What role does the free text play? A: Guidance and findings. It steers Normalize and triage, and it can add its own findings, as a trusted extra source.
- Q: When the fetch finds no new GitHub feedback but I gave instructions, what happens? A: Stop, as today. The instructions apply only to a round with new GitHub feedback.

## Assumptions

- Mode flags come first. The instructions start at the first word that does not start with `-`. Any other flag is still rejected.
- Instructions that are only a number, `#n` or a PR URL are rejected, since `/jam:feedback` finds the branch's PR itself.
- The capture header keeps the instructions in a new `instructions` field, so a resumed import applies them. A missing field means null.
- A finding the instructions add has the source `instructions`, with the part of the text it comes from quoted.
- Triage records a decision the instructions name without asking, also in interactive mode.
- The change covers the Claude, Codex, Gemini and Antigravity plugins, and the README. The glossary gets no entry: "instructions" is plain English.
