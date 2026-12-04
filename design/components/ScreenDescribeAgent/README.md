# Describe an agent

The second way of [New agent](../ScreenNewAgent/README.md). The dialog asks for two things, and **Draft it** makes one call to
the chosen model.

- **What should it do?** A Textarea in the person's own words. The hint says that a website is only given when it is named there.
- **Model that drafts it.** A Select of the aliases, routes and models there are, with the `default` alias first. The hint says
  that the description is sent to it. With no model connected, the field gives way to a line that says so and a Button that opens
  Providers.
- While it works the primary button shows a spinner. A failure stays in the dialog, in a Callout, with the text kept.

The draft opens on the **creation page**, nothing saved. An info Callout above the form says which model drafted it and what the
call cost, that nothing is saved, and lists two things when there are any: **Left out** (a server that is not on, a website the
description does not name, a level a draft may not have) and **The model says it also needs** (plain text, never a link or a
control).
