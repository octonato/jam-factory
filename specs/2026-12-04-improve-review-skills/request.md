# Request: session-20261204-1118-fa1c7d9

- source: description

I was on a session and got this conversation:

ME:
 what I miss the the submission report.                                                                                                               
  previous the skill would produce a submit report that I could send to the author. Before generating it, it would check if another reviewer had       
  submitted similar findings and remove the duplicates.                                                                                                
                                                                                                                                                       
  this seems to be gone     

AGENT:
The submit step still exists, but /jam:review only runs it in a review session. This branch had no factory session yet. With no argument, the skill
  then starts a vibe session from the branch, and a vibe session's round ends at triage. It never reaches Submit, so you got no submit.md and no
  duplicate check.

  You get a review session in either of these cases:

  - You pass the PR number: /jam:review 6333.
  - The branch already has a live review session.

  You have two ways forward now:

  1. I run the submit step on round 1 now. I follow submit.md with the round 1 report and PR #6333. It writes round-1/submit.md and removes findings
     that PR comments already cover. Then I set the session to done. No new review runs.
  2. Archive this session on Jam Board and run /jam:review 6333. That starts a proper review session and ends with Submit. It runs the whole review
     again, so it costs another round of agents.

  I recommend option 1. Should I go ahead?


----------------

The problem here is that this is not convenient. If I run /jam:review on a branch that I'm reviewing, then it should be clear that I'm doing it to submit the review. Not to fix it for the author. 

So, 
- if I'm on a impl session, the /jam:review is another verify/review round 
- if I'm on a worktree without an open session, then it should default to a submit. Unless I explicitly pass --fix
