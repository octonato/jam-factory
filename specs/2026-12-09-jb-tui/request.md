# Request: session-20261209-1809-c083cf1

- source: description

I want to make it a TUI now. The TUI should have similar functionality as the Jam Board. However, we don't need to build everything right now. 

I gave you access to a previous application I have called octodeck (odeck). Not saying that you should copy eveyrthing, but some elements might be useful. 
Btw, odeck was inspired on lazygit. jam-board TUI should follow the same path.

For the jam-board TUI, I want to take a different approach. 
In odeck it's centred on the repos. For jam-board, I want to center on what are the current work that I need to monitor. 
I will sketch short list of features to start with:

- the executable shoud be call `jam-board`. We keep the `jb` for now.
- main screen should show ongoing work
- ongoing work are: my implementation session (with or without open PR) and PRs from others that I'm reviewing
- we should present my sessions on top on it's one pane (shortcut 1)
- ongoing PR reviews on another pane underneath (shortcut 2)
- each item should have an indication telling me if there is something to act upon
  - on my PRs it means someone reviewed it
  - on PR that I'm reviewing, the author added comments or commits
- when I select a line, I should be able to run some commands. Similar to odeck and Jam Board Desktop
  - z open in Zed
  - i open in IntelliJ
  - g open lazygit
  - t open a session in Rex (that's my new Terminal). If the session already exists, we should jump to it. If not, we should create one.
    sessions in Rex should have a deterministic name. We will use org/repo/branch. Check rex-experiment that I added here, but ignore remote sessions. That will be for later.
  - j should open the worktree in Jam Board Desktop (in standloned equivalent to jb)


I think this is good enough to start. Let's take this a MVP. Once I have that first version, we will iterate more.
