# Request: session-20261210-1840-646ef77

- source: description

loading JB TUI is still taking too long. 
In a previous session I asked to load it from the jam server that should have most of the information already instead of using gh

This is still not working properly. 

First, most of the information is known locally. Which are the repos and checkouts worktrees. 
We should be able to load this already. Everything that is known locally should be loaded immediatlly.

Then, in a background thread we should call jam server to collect the rest of the information. 
We can make different calls to jam server, one per line and start to re-draw each line. 

Hitting the jam server is never a problem, the problem is hitting github as I can get rate-limited. Now, most probably the jam server will need to hit github as well for each line, but it does it on a throttled loop (confirm this info). In any case, the TUI should hit the jam server. 
We need to have it in a throttled loop as well so the TUI gets the updates the jam server collected. 

Or, we can open socket between the TUI and the server and get the updates streamed as soon as they arrive.
