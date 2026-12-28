---
name: resume
disable-model-invocation: true
description: "Resume the branch's Jam Factory session at the stage it reached: a build session, a vibe session, or a review session interrupted while fixing. It finishes an interrupted feedback import first. Add -a/--autonomously to never ask, or -i/--interactive to approve every step. Never merges or pushes."
argument-hint: "[-a|--autonomously | -i|--interactive]"
allowed-tools: Bash(echo *), Bash(git rev-parse *), Bash(git branch --show-current), Bash(date *), Bash(*/scripts/draft.sh *), mcp__plugin_jam_jam-factory
---

Resume my current session.

What I gave you: $ARGUMENTS

Worktree: !`git rev-parse --show-toplevel`

Current branch: !`git branch --show-current`

HEAD: !`git rev-parse --short HEAD`

Read `${CLAUDE_PLUGIN_ROOT}/skills/take/state.md` before you start. It holds the tools and the format of every file this skill writes.

Then read `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md`. Use its **Where things are**, **Modes** and **Rules** sections as written. Its sections **Spec** to **Done** run when a step below sends you to one. Where they name **Pick the command**, read **Pick the session** below. Skip its other sections.

## Pick the session

If the current branch is empty, HEAD is detached. Tell me to switch to a feature branch and stop.

Take the flags out of what I gave you:

- `-a` or `--autonomously`: the mode is `autonomous`.
- `-i` or `--interactive`: the mode is `interactive`.

If I passed both flags, tell me they conflict and stop. Ignore anything else I gave you, and tell me so.

Find the session. Call `list_sessions` with `org`, `repo`, `branch` and `category: session`. When it lists a session, use its `session` value as the session id. List its files with `list_files`.

- **No session, or a session without `session.json`**: call `list_sessions` with `category: review`. If it lists a live review at `triage` or `implement`, or `blocked` at one of them, use it as the session and go to **Resume**. If it lists another live review, tell me that `/jam:review` resumes it. Otherwise tell me the branch has no live session, and that `/jam:take` starts one. Stop.
- **The session holds `session.json` with `finalized: true`**: tell me the session is finalized and stop.
- **The session holds `session.json` and a pending feedback checkpoint**: `feedbackImport` is not null, or `list_files` lists `feedback-pending.md` or `round-{round + 1}/reviews/github-feedback.md`. Read `${CLAUDE_PLUGIN_ROOT}/skills/take/feedback.md` and follow **Resume import**.
- **Anything else**: go to **Resume**.

## Resume

Read `session.json` with `read_file`. If I passed a mode flag, set `mode` to it.

If its `flow` is `vibe` and its `round` is `0`, read `${CLAUDE_PLUGIN_ROOT}/skills/take/vibe.md`. Go to its section for the `stage`: `implement`, `done` or `blocked`.

Otherwise, go to the section of `${CLAUDE_PLUGIN_ROOT}/skills/take/SKILL.md` for its `stage`:

- `spec`: **Spec**
- `plan`: **Plan**
- `implement`: **Implement**
- `verify`: **Verify**
- `triage`: **Triage**
- `done`: **Done**
- `blocked`: show me the `blocked` reason. Ask me whether I fixed the cause. On yes, set `stage` to `blocked.stage` and `blocked` to `null`. Then go to that stage.

In a review session, when a section sends you to **Verify**, tell me that `/jam:review` runs the next round, and stop.

Tell me the session id, the mode, the stage and the round in one line before you go on.
