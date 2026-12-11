# Request: session-20261209-1857-3571819

- source: description

some improvements in the pane layouts

- My work and reviews tabs should have the same layout  
- create sections per org/repo, like in odeck (a will give access to its sources)
  first the org/repo, then the worktree is a identation

- CI indicator is too small, make it a text: Failing / Passing
- indicate when there is a Rex session attached to it

table needs to have headers (in both panes)

Worktree | PR number | PR title | CI | author | status | diff

worktree = path starting on org
pr number if exists (blank otherwise)
pr title if exists, first commit othwerise, and then blank is nothing was committed
CI = failing or passing or running
author = github handle, my PR get by defaul `githubUser` even when there is not PR open
status = draft, review requests, to review, ready
  to review means is not a draft, but doesn't have a explicit review request. 
  ready is: PR was approved by some one
diff = show the diff status as in jam board desktop

Notification is dot stays here it is now. In front of the line
 
Make sure to not poll gh directly. All this information should be already present in jam factory server
