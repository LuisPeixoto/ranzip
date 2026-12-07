# ApprovalCard

The moment Ranzip stops and asks a person: the tool, the exact arguments, why, and a fingerprint of the call.

- The answer is bound to this call by hash and can be given once. It survives closing the app.
- Shows what the change would do: a SQL statement highlighted, a file diff, a message preview.
- Actions: Approve (primary), Refuse (secondary), and "Approve and don't ask again" as a ghost button when policy permits:
  only for an agent's run, only where it would change something, never for a call only a person may approve. A line under the
  card says what it does: the run stops asking about that tool and the agent gets a new version that always allows it. The
  confirmation is a toast that names the version.
- An approval from a sub-run or a workflow step names where it came from ("asked by researcher, 2 levels down").
