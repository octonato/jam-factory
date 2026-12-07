# Request: session-20261207-1914-b5e29e1

- source: description

I want to make some changes to the PR page. It's getting quite confusing to visualise

1) there is a span with the class 'marker' - this contains the worktree path
   It's red now with a dot and that confuses me with the notification.
   We will remove the dot. We will make it green.
   It shoud display before the title and never right to `target-branch <- feature-branch`

2) if there is an open PR for the worktree, we show `target-branch <- feature-branch` under the worktree local path

3) it is displaying temporary branches created by the agents, eg: tmp/claude-502/something. We need to filter those out.

4) a notification dot doesn't make it clear that we have updates. We need a better icon for that. We can use a bell instead. Make it orange as red gives the impression there is a problem.

5) remove the worktree button (left from zed button). Instead, make the row clickable. Today I can click on it, but nothing happens. 
   So, click opens the worktree. Cmd+click opens in standalone (standalone is working)
