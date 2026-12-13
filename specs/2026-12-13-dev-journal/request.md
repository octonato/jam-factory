# Request: session-20261213-0931-ce1d6b0

- source: description

I would like to start a dev-journal. 
The idea is to have a folder somewhere in my system, defaulting to ~/.jam-factory/dev-journal/

the journal will be basesd on {org}. It will contain a agent journal and a developer journal. 

assuming two orgs: acme and octonato

When I perform some action on acme org, we initiate two markdown files:
- acme/2026-12-13/agent-journal.md
- acme/2026-12-13/dev-journal.md

Whenever we finalize a session, we write to the journals.

- in the dev-journal is a quick entry about the task that was just performed.
- in the agent journal we create an entry as soon as we start it. And we keep updating it during the session.
  Watch out: it's one agent journal per org, per day. More than one session might right to it at the same time. We need to keep track of the session id in the session, but I don't want to see it when I render the markdown file.
  The agent should include a description of deferred issue as well as any summary of discussion we had. Deferred issues should include engouth information (title and description) to allow me to greate a github issue. Add a link like 'create issue' underneath it. The link should open the issue form on github and fill it with title and description.

In both cases (agent or dev), if there are known github issues or PRs, we add to it as well. We create links pointing to it.

before we start, I want to discuss the layout. Make me some proposals. 

One last point, I will open the journal in programs like Obsidian and alike. So having links between the journals or across days is a good feature.
