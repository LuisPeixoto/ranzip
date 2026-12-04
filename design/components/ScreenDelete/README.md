# Delete

Choosing what to delete and confirming it: runs are selected in the list, and one dialog says what goes, what stays and where it was used.

- Built from PageHeader, Segmented, Checkbox, List rows with an IconButton, Badge and Modal.
- The dialog's title is the question and counts what goes ("Delete 3 runs?"). The danger button repeats it. Never "OK".
- Two short lists under it: **Deleted for good** and **Kept**. When something uses the thing (an agent that uses a provider), a Callout above them names it.
- A run that is still going offers **Stop and delete** instead.
- Choices that go with the deletion (an agent's conversations, what it remembers) are Checkboxes under the two lists, off until
  the person turns them on.
- The same dialog confirms every removal in the product: conversations, agents, providers, teams, workflows, evaluation runs, memories and connections.
- *Delete all finished* is a ghost button beside New run; the selection bar appears only while something is selected.
