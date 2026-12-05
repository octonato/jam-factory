# Request: session-20261205-0812-07f7df6

- source: description

I want to rethink the main page. 
We will remove the three tabs: GitHub, Session, Terminals

We will replace with a dashboard with information about the different repos in the config

We will show it as tiles. The order should be the order in the config file. 

The tile should show:
- the repo name as seen in GitHub as title
- org/repo as in config (not the real one)
- the latest version as seen in GitHub
- number of PRs on the repo
- number of worktress
- total number of ongoing sessions in the worktrees
- total number of ongoing terminals in the worktrees 
- a refresh button for the repo
- a + button to start a worktree on that repo. Same functionality as the + button on the PR page.
- on click, opens the PR page for that repo
- on cmd+click, opens the PR on a standalone page
- periodic repo refresh when the page is being displayed. Refresh every 5 mins and trottled across the repos to avoid hitting github n times at the same moment
  

Regarding name and version, I want to know if this info can be obtained using some API. I don't want you writting code to scrap the page. Either we do it by using an API call or we add the name to the config and we drop the version.
