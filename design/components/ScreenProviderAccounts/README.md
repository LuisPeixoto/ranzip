# Accounts of a provider

A provider can have several accounts; one is in use. Each model can be turned off and has its variants.

- Built from List, Card, Badge, Switch, Chip and Button.
- The account in use is marked and switched with one action; a removed account takes its secret with it.
- A model that is switched off is skipped by routes and cannot be asked for by name. A variant (`#high`, `#max` or one you define) is a named set of settings laid over the provider’s and the model’s.
- A command account shows its command and whether it is approved; revoking the approval stops it until it is approved again.
