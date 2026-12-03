# Agent chat

A conversation with an agent or a team: messages, delegations, tool calls and approvals in the order they happened, with what the team knows and spent beside it.

- Built from List, ChatBubble, DelegationCard, Callout (inline approval), Composer, Avatar and KeyValue.
- Three columns: conversations, the thread, and the team panel. The composer's send button is the only solid accent besides an open approval.
- The conversation in view (and any row under the pointer or the keyboard) offers *Rename* and *Delete*; *Delete all conversations* sits at the foot of the list. Both deletions use the dialog of ScreenDelete, with a choice to forget what was remembered from them.
