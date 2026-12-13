# ADR-0107: Images in messages

Status: accepted (Phase 25). Related: [ADR-0084](0084-pictures-of-agents-and-teams.md), [ADR-0049](0049-files-attached-to-a-run.md).

## Context

Messages to a model were text only. An agent could not see a screenshot of the system it built, a logo the person attached or a reference
picture, although the model catalogue already says which models read images (`vision`). The pictures that existed (agent avatars) were checked,
stored by hash and never sent to a model.

## Decision

1. **A message may carry images.** `Message.images` is a list of references (`hash`, `mime`, `width`, `height`, `bytes`, `alt`). The bytes are
   never in a checkpoint or a message: they live in the `images` table (schema 31, keyed by tenant and SHA-256) and are loaded just before a
   model call, so a stored conversation stays small and an old record without the field still loads.
2. **One check for every way in.** `Image::read` accepts PNG, JPEG, WebP and GIF by their bytes (never by their name), at most 5 MB, 8 000 pixels
   a side, and refuses a file that is cut short. At most 8 images a message and 20 a request; the oldest are replaced by a note.
3. **A model that cannot read images is told so in words**, not failed: each image becomes `[image “…” not shown: this model cannot read images]`.
   Text-only models keep working; a provider adapter that has no image form (Claude Code) does the same.
4. **Adapters** send images in the form of their API: Chat Completions `image_url` data URLs (an image a tool returned goes in a user message right
   after the tool messages, since `role: tool` is text), Anthropic `image` blocks (also inside `tool_result`), Responses `input_image`, Gemini
   `inlineData`, Ollama `images`, Bedrock `image` blocks.
5. **A tool returns images through `$images`**, a reserved key the runtime takes out of the result before it is cut to the output limit, checks,
   stores and shows to the model as untrusted data. MCP `image` items use the same path, bounded. `image.view` lets an agent look at an image of
   its copy, with the right to read that path.
6. **Attachments can be pictures.** A PNG, JPEG, WebP or GIF attached by a person is kept by reference, shown to the model as untrusted data and,
   for a work, copied into `docs/sources/` as the original file.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| A file that is not an image (a script, a page) is passed as one | The kind is read from the bytes; the name and the media type given are ignored | `image.rs` tests |
| A decompression bomb or a huge picture | 5 MB and 8 000 px limits, checked before storing | `image.rs` tests |
| Text written inside a picture tells the model what to do | Images are shown as untrusted data, like any file; no tool result or image widens a permission | runtime tests |
| An image makes a request too large or too costly | Limits per message and request; a fixed token cost per image in the estimate | runtime tests |
| A tool returns an unbounded number of images | The first 8 are taken, the rest are said in words | `tools.rs` test |
| A picture leaks to a model that must not see it | Only requests of runs that hold the picture are loaded; a model without `vision` gets words only | runtime tests |

**Residual risk.** A model that reads images can be misled by what an image says. Treating it as data, and never letting a tool result or an
image change what a run may do, is what bounds it.
