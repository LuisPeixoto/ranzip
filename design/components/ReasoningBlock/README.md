# ReasoningBlock

What a model was thinking, folded away until a person wants it. It sits above the answer it led to, in the chat and in the run view.

- Header: the `sparkles` icon, *Reasoning*, a live dot while it is still arriving, and a chevron. The whole header is the button.
- Body (folded by default, open while a person opened it): the text as plain, muted, selectable text with its line breaks, on
  `panel-2`, at most about 12 lines before it scrolls on its own.
- A note under the body when it was cut at the size limit. It is shown as text, never as Markdown: it is a record, not an answer.
- Props: `text`, `live`, `cut`.
