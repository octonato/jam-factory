# Request: session-20261215-1810-40e3ad0

- source: description

In the board TUI, we will introduce a thrid pane, on the right side of 'repos' pane.
the new pane will replace the PR pane that opens in a model

by default, it will display the PRs from the selected repo on the PRs pane
We can load or refresh the list by hitting Enter on a repo (pane 2) or on a main branch (pane 1). 
In both cases, we won't open the PR modal anymore. We will remove this modal.
Instead, we will load the content in the pane3 (new PR pane)

When pressing Enter on a main branch (pane 1), the equivalent repo should be selected on pane 2 and its PR list loaded on pane 3. 
Focus should change to pane 3. 

Pane 1 can by default take 60% of the height. While pane 2 and pane 3 (horizontally next to each other) can take 40%.

In addition to the new pane, I want a notification system to see when there are new branches created. 
On the right of the PR number, we add the same arrow pointing up we use to notify that a PR has activity.
 Note, the notification it is not based on number increase, but on new PRs. A new PR can be added while another is merged and that won't increase the PR counter.  
Esc on that selection dismiss the notification. 

We must regurarly check if there are new PRs for repos. A new config per repo should drive it. Pool is in minutes. 
If absent, we poll on a default interval (5 min). A negative value means, do not poll for this repo.
Polls should be throttled. We don't need to pool exactly every n minutes. Some drift is desirable. And we should avoid polling different repos at the same moment. 

Polling is done by the server, never by the TUI. TUI polls the server for updates and that can be intensive, since local and won't trigger rate limiting from github
