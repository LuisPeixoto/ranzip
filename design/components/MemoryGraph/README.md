# MemoryGraph

The canvas of the [memory graph](../ScreenMemoryGraph/README.md): what is remembered, drawn as shapes joined by lines and laid out
by its own small physics.

- Shapes carry the meaning: a large disc owns memories, a ring is a subject, a small square a conversation; a disc is a fact,
  a diamond a preference, a triangle a learning. Colours (accent, info, ok) only repeat it.
- A waiting memory has a dashed `warn` outline; a replaced one is drawn at under half strength.
- Lines: `line-strong` solid for *holds* and *about*, `faint` dotted for *learned in*, `faint` with an arrow head for
  *replaced*, accent for *related*, thin dashed accent for *alike in meaning*.
- The selected node has an accent ring, the one the keyboard is on a ring in `fg`. Pointing at a node keeps its neighbours and
  fades the rest, and names it in full; its words are drawn last, over everything.
- Owners are always named, over every shape; subjects and conversations only when there is room.
- It is a focusable region: arrows move, Enter selects, Escape clears, + and − zoom, 0 fits. What the arrows reach is
  announced. With reduced motion the graph is drawn only once the layout has come to rest, worked out in short slices so
  the screen stays awake.
