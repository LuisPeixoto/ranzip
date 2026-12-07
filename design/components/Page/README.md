# Page

The scrolling body of a screen, under which every screen is built. **A screen uses its window:** it has no maximum width and is never a narrow
column in the middle of a wide window.

- Padding grows with the room: 24px, then 28px by 32px from 800px, then 32px by 40px from 1400px. The room is asked of the container, not of the window,
  because the sidebar takes part of it.
- Lists of cards add columns as the room grows (`card-grid`, 320px at least a column); rows of figures share it (`tile-grid`); cards of uneven height flow in
  columns (`card-columns`, 420px).
- A form takes two columns from 900px. Settings puts a section menu on the left from 900px, and tabs above below it.
- What is alone on a screen (an empty state, a canvas) takes the width and the height that are left (`fill`).
- Only running text keeps its measure, about 62 characters: paragraphs and conversations.
