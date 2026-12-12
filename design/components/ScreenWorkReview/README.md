# Work · Review

The one place where a person reads what a finished piece of work did and decides what leaves the computer. It is a Card at the top of the main column of the Work screen, above the goal. Opening an item of the Inbox that says *items to send* opens the same screen and puts the Review in view.

- Built from Card, Badge, Callout, Checkbox, Button, CodeBlock, Skeleton, Modal and the helpers of the Work screen. Its head says *Review* and counts what still stands.
- **What changed.** The files and the lines added and removed, with *See changes* (the same patch as the Work screen). Before a hand-over: *The work has not handed anything over yet.*
- **Problems found.** Each with a severity Badge (the word *Critical*, *High*, *Medium* or *Low*, never colour alone), a status word, the agent that has it, the cause, the fix and the command that proved it. The ones that still stand are first.
- **Decisions by agents above.** One line each: *<agent> asked, and <agent above> gave <access>*, with why. Only an agent above may give access, and only what it holds; the line is the record.
- **To send (the outbox).** One row per item: a checkbox, the preview as plain text, the agent that asked, the state as a word, and *Show the exact call* (the arguments in a CodeBlock). Waiting items are ticked at first; an item whose sending failed is not, and says why. Each open item has *Discard*.
- **May already have gone out.** An item that was being sent when the program stopped is in a warn Callout with two buttons, *It went out* and *It did not go out*. It is never sent again by itself.
- **Closed items** (sent or discarded) are listed with their state and cannot be changed.
- **Deliver** is the one primary action of the card. Its dialog says exactly what happens: the branch that is added to the repository, that nothing is merged, and how many items go out (zero is a valid answer), then lists those items. After it, each item shows *Sent* or *Failed* with what the tool said. A failed item stays in the outbox.
- **Undo delivery** appears once the branch is in the repository. Its own dialog says that it removes only that branch, only while it is still what was delivered, and that what was already sent is not taken back.
- **States.** Loading (a Skeleton), empty (*Nothing waits to be sent*), error (the outbox could not be read: nothing can be sent), success (the result list) and disabled (nothing to deliver, or the work is still running, with the reason beside the button).
- Everything an agent or a tool wrote (a preview, a problem, a reason, what a tool said) is one line of plain text, cut at the end. Ticks are kept by the item's id, so a refresh never changes what is ticked.
- From 960px the card sits in the main column; below, it is the first card. Long words break; nothing scrolls sideways.
