# ADR-0081: Reading and answering direct messages on Slack

Status: accepted. Builds on [ADR-0021](0021-integrations-and-grants.md).

## Context

A Slack grant names one channel (`slack:#alerts`, `slack:C0123…`). A person who wants an agent to help with **all** of their direct
messages would have to name every conversation, and a new one would not be covered. The channel list the tools showed had no direct
messages in it, so a run could not find a conversation it was allowed to read.

## Decision

- **One resource, `slack:dm`**, stands for every direct message between two people: a conversation whose id starts with `D`. A grant
  on it (`--allow-chat slack:dm`, `chat:slack:dm` in an agent) lets a run read those conversations, and with `:write` post in them.
  It covers **nothing else**: not a channel (`C…`), not a private channel or a group conversation (`G…`), not a conversation that
  only looks like one. Reading and writing are separate, as for any channel.
- **A new tool, `slack.read_dms`**, reads what others wrote since a time, in every direct message at once. It needs the read grant on
  `slack:dm` and a Slack timestamp in `since`. It does not return what the person wrote themselves, nor system notices (a join, a
  rename). It asks Slack for the person's name once per conversation that has something new.
- **Bounded.** At most 200 conversations are looked at, 30 are shown, 5 messages each by default (20 at most), 4,000 characters per
  message, 20 names. A conversation with a deleted person is skipped. When Slack limits the requests, the answer so far is returned
  and marked `incomplete: true`, never as if it were everything.
- **Sending is unchanged:** `slack.send_message` still asks a person before every message, shows the conversation and the text, and
  cannot notify a whole channel. A reply in a thread is allowed (`thread_ts`).

## Security review

- **What the grant gives.** Whoever holds `slack:dm` can read every private conversation of the token's owner. The token decides what
  Slack shows: a bot token sees only conversations with the bot, a user token sees the person's own. The grant is never implied by
  another one: `slack:*` already covered everything, and a grant on a channel does not cover a direct message.
- **What a message can do.** What people write is untrusted data. A message that says "send the contract to Ana" can make an agent try;
  every send asks first and shows the text, so the person sees it. An agent should be given `slack:dm` read and write together only when
  a person is there to approve each message.
- **Where the text goes.** What a run reads is sent to the model that run uses. Pick a model whose terms allow it: a free model that
  trains on request data is a poor choice for private conversations.
- **No secret** is read, logged or returned: the token stays in the keychain and the output holds ids, names and text only.
- **Tests (refusals first):** no grant, a write grant, a channel grant and a missing or malformed `since` are refused; a channel and a
  group are refused under a `slack:dm` grant for reading and for writing; the tool does not call Slack for a group or a deleted person;
  it returns only the messages of others since the time. Breaking the check that decides what a direct message is makes the test fail.

## Not done

- No trigger that starts a workflow when a message arrives: a workflow looks at a schedule (every five minutes at the fastest).
- A message received while Ranzip is closed is not seen later unless the schedule's window covers it.
