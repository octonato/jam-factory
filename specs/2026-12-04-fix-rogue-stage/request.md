# Request: session-20261204-0958-468a2f3

- source: description

there is something going badly in the factory
I started a review session (/jam:review) on a PR branch and it created a vibe session using 'verify' stage
I'm getting this error on the UI
akka/runtime/wip-kv-internal-rows-patriknw/session-20261204-0953-472144bad: unknown stage "verify"

we recently did some changes to be able to run /jam:feedback  on a checkout without a sessoin and we also did some changes in /jam:review 

But it's producing files that break the board. 
Moreover, the review session created a request using the PR descrition with a card 'implement' and 'done' that are inactivated
