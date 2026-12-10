# Request: session-20261210-1821-a09016b

- source: description

I want to change how I finalize implementation sessions. Or any session in which I modified any code. 

First, if I ran in non-interative mode, the agents might leave lots of open questions and deferred items. 

When the session is done, I want it to ask me if I want to go through all the deferred and open questions. 
We wil then look one by one, discuss and decide what to do. 

I might just skip the phase, but that must be a explicity action. 

And then, I want a new command /jam:finalize-session

Here is what it should do:
- We archive the session. This should work the same as the archive button in the Jam Board Session. Meaning, if the repo has a specDir, we should copy the specs to it and then archive.
- a new config should be added: 'pr-enabled'. Boolean, default to true
- if 'pr-enabled' is true (or absent), write a PR description in .nogit/ in yaml
  it should have a title and description
  the description should be short, but should contain any important informations to help reviewers, eg: deferred issues, design decisions. 
  I should be presented with the text before it's saved to .nogit/
- if 'pr-enabled' is false, it means that I merge it directly to main. 
  In such a case, the agent should ask me it I want to merge. 
  If I confirm, agent should do a squash merge from my worktree to `main` (usually at ../main). Ask if not accessible.

Apply this rule at the end this session:
 - ask me the open questions
 - merge it on main (this repo is pr-enabled=false, I will add the config already)
