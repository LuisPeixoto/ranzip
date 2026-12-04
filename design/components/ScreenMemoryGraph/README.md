# Memory graph

What agents remember as a map: who holds each memory, what it is about, where it was learned and how it changed over time.
It opens from the *Graph* tab of the Memory screen (every agent) and from *Graph* on an agent's **Memory** tab (that agent).

- **Nodes.** An agent (or *Everything*, a project, a conversation) is a large disc with its name. A subject is a ring. A fact
  is a disc, a preference a diamond, a learning a triangle; a conversation something was learned in is a small square. The
  shape carries the kind, never the colour alone.
- **State.** What waits has a dashed outline in the warning colour; what was replaced is faded.
- **Edges.** *Holds* and *about* are solid lines. *Learned in* is dotted. *Replaced* is an arrow from the newer to the older.
  *Related* is a solid accent line; *alike in meaning* (when an embeddings model is chosen) a thin dashed one.
- **Reading it.** Hovering or selecting a node keeps its neighbours and dims the rest. Drag to move a node or the view,
  scroll to zoom, *Fit* brings everything back. The search dims what does not match; the Chips hide kinds, what waits and
  what was replaced.
- **The panel** beside it shows the selected memory: its words, badges, where it came from, *Open the run*, *Edit*, *Undo*
  (something learned) and *Forget*, with the usual confirmation. With nothing selected it explains the shapes.
- **Over time.** The timeline below runs from the first memory to today; moving it shows what existed then, with how many
  were learned, confirmed again and corrected in that week.
- **Without a pointer.** The graph takes the focus: the arrow keys move to the nearest node in that direction, Enter opens
  it, Escape lets go, + and − zoom. *List* shows the same nodes as a list, which is what a screen reader reads. With reduced
  motion the layout is worked out before it is drawn.
- Above 1,500 memories they are gathered by subject, and the screen says so.
