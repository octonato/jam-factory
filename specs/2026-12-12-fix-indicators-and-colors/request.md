# Request: session-20261212-1157-47021d6

- source: description

I'm start a new session to brainstorm about it

maybe we should just handle that in a another way.
Here is my idea
Instead of realying on the agents to returns characters that we have to capture, we configure agent hooks. 

We write a status file in {worktree}/.nogit/ when a session starts. 
Defaulting to idle.

When the agent start to do some work, we change it to 'working'
If the agent prompt for input it becomes 'blocked'
`done` when the current session is finished. 

We can also let the jam-server write it, but the problem is that not all sessions I run starts a jam session. 

Another idea, the server holds the state. But the hooks call a mcp that updates the server.
So, even if we don't start a jam server, we can have some sort of lite-session which is a agentic session without a jam session
The hook keep sending updates. If it's a lite-session or a jam-session doesn't matter. Or maybe we should keep it apart. 

One thing is the agentic session status and another thing is the jam-session. 

I see one case where we can get a stale session. A agent dies or is abrutly stopped and don't get the change to call the hook to update the state. 
We can consider it an acceptable gap
