# Request: session-20261206-1554-11ac6c4

- source: description

# Notifications

## Goal

Show events that need me in one place, without interrupting me. A red dot tells me there is something new. I go there when I choose to.

## Decisions

- Events:
  - **Review ready**: a review session's round reached `done`. Its comment waits for me to read and submit.
  - **Review blocked**: a review session reached `blocked`.
  - **New commits**: a watched PR got a new head. Spec 05 adds this event.
- Rounds that `/jam:review` adds to my own build or vibe sessions give no notification.
- The server detects the review events by polling the `session.json` of live review sessions every few seconds. An event fires when the state changes. The server stores the last state it saw, so a restart does not fire the same event twice.
- The server stores the notifications, so they survive a restart.
- A red dot shows while there are unread notifications.
- Each item has a checkbox. A Clear button clears the ticked items.
- A click on an item opens the related worktree page and clears the item. ⌘-click opens the worktree page in its own window.
- The arrow keys move the selection. ⌘R marks the selected item as read.
- Read and cleared are the same: the item leaves the list.

## Open questions

- Where does the page live? I'd put a bell with the red dot in the header, next to the "Jam Board" title, that opens `#/notifications`. Standalone windows hide the header.
- ⌘R is "Reload GitHub" in the app menu, and the menu gets keys before the page does. Should the menu pass ⌘R to the notifications page, or should the page use another key?
- Should a click on "review ready" open the review session item, instead of the worktree page's default item?
- What does an item show? My guess: the repo, the PR number and title, the event and the time.
- Does a repeated event update the unread item, instead of adding one? For example, one unread item per worktree and event.
- What happens to an item whose worktree was removed?
- How often does the server poll the session files?
- New glossary terms: **Notification** and the page's name.
