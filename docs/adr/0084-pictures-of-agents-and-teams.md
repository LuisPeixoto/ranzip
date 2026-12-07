# ADR-0084: Pictures of agents and teams

Status: accepted. Adds to [ADR-0024](0024-agents-and-versions.md).

## Context

An agent or a team could look like one of a dozen emoji. People asked to give them pictures of their own, to tell them apart.
A picture is a file somebody else may have made, it can arrive inside an imported agent file, and it is shown in the app's own
window, so it is untrusted input.

## Decision

- **PNG, JPEG and still WebP only. Never SVG**, which can run scripts and load other addresses.
- **The bytes decide.** The kind and the size in pixels are read from the picture itself, never from a name or a stated type. It
  must be whole, with nothing after its end, at most 256 KB and at most 1024 pixels on a side. A moving picture is refused.
- **Kept once, by its hash.** The definition holds `avatar.image`, the SHA-256 of the bytes; the bytes are in `avatar_images`,
  separate for each tenant. A version that names a picture cannot be saved unless the picture is there, and it is checked again
  when read. The emoji and colour stay, and show where the picture is not.
- **The app makes it small before sending it.** It cuts a square, draws it at 256 pixels and sends a PNG, or a JPEG when the PNG
  is too large. Only the result leaves the window; the original file, and anything written in it about where and when it was
  taken, is not kept. The command line keeps the file as given, after the same checks.
- **Shown only as a `data:` address built by Ranzip.** The window's content policy allows pictures from itself and from `data:`
  and from nowhere else, so a definition cannot make the app fetch anything.
- **A file carries it.** Export writes the picture as `data:image/…;base64,…` in `avatar.image`; import reads it with the same
  checks and stores it. Nothing but that form or `sha256:<hash>` is taken: no web address and no path. The limit of an agent or
  team file grows from 512 KB to 768 KB.
- **A picture changes no permission** and is not part of what a model is sent.
- **Deleting an agent or a team deletes its picture** when nothing else shows it, and the database log is emptied
  ([ADR-0086](0086-deleting-what-a-person-chooses.md)).

## Limits

- Replacing a picture keeps the old one while an earlier version still shows it, so that rolling back works.
- A picture that was chosen and never saved stays in the database until some agent or team is deleted more than a day later.
- The checks read the structure of a picture, not every pixel. Drawing it is left to the system's web view, which is kept up to
  date by the operating system.
- Photographs can show people and places. They are stored as any other content of yours, unencrypted, in the data folder.
