# Assistant

The start screen: you say what you want and the assistant reads the platform, answers, and proposes plans.

- Built from List, ChatBubble, Markdown, ToolCallCard, PlanCard, Callout, Composer, Avatar and KeyValue.
- Three columns: conversations (rename, delete, *Delete all*), the thread, and a panel with the progress of the plan, what waits for
  you and the model and cost of the conversation. The panel hides below 1100 px.
- The assistant's reads are folded into one line ("Looked at the platform"), opened for the exact calls.
- The only solid accent is the composer's send button, or **Approve plan** while a plan waits.
- With no model connected the composer gives way to a Callout with a Button that opens Providers. An empty conversation shows an
  EmptyState with four things to try, as Chips.
