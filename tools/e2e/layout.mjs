// What the layout scenario looks for on a screen: runs inside the page, so it is written without anything from outside it.

/** Problems of the screen that is shown: it scrolls sideways, something is outside the window or cut, or text that skipped the catalogue. */
export function layoutProblems() {
  const problems = [];
  const width = window.innerWidth;
  const page = document.documentElement.scrollWidth;
  if (page > width + 1) {
    // Say what makes it: elements past the window edge that no ancestor clips or scrolls (a table in its own scroller is not it).
    // An absolutely positioned element is clipped only by an overflow box at or inside its containing block (the nearest positioned
    // ancestor); anything further out cannot hold it, which is how a visually hidden label inside a scrolling table widens the page.
    const clipped = (el) => {
      let escaping = ["absolute", "fixed"].includes(getComputedStyle(el).position);
      for (let parent = el.parentElement; parent && parent !== document.documentElement; parent = parent.parentElement) {
        const style = getComputedStyle(parent);
        if (escaping && style.position === "static") continue;
        escaping = false;
        if (style.overflowX !== "visible") return true;
        if (["absolute", "fixed"].includes(style.position)) escaping = false;
      }
      return false;
    };
    const loose = [...document.body.querySelectorAll("*")].filter((el) => el.getBoundingClientRect().right > width + 1 && !clipped(el));
    const wide = loose
      .filter((el) => !loose.includes(el.parentElement))
      .slice(0, 4)
      .map((el) => `${el.tagName.toLowerCase()}.${String(el.className).split(/\s+/).filter(Boolean).slice(0, 5).join(".")} to ${Math.round(el.getBoundingClientRect().right)}`);
    let detail = wide.join("; ");
    if (!detail) {
      // Nothing loose: say which container grows, by the chain above the element that reaches furthest.
      const furthest = [...document.body.querySelectorAll("*")].sort((a, b) => b.getBoundingClientRect().right - a.getBoundingClientRect().right)[0];
      const chain = [];
      for (let el = furthest; el && el !== document.documentElement; el = el.parentElement) {
        chain.push(`${el.tagName.toLowerCase()}.${String(el.className).split(/\s+/).filter(Boolean).slice(0, 3).join(".")}[${getComputedStyle(el).overflowX} client ${el.clientWidth} scroll ${el.scrollWidth} right ${Math.round(el.getBoundingClientRect().right)}]`);
      }
      detail = `body ${document.body.scrollWidth}, html ${page}; the furthest element sits in ${chain.slice(0, 7).join(" < ")}`;
    }
    problems.push(`the page scrolls sideways (${page} wide in a window of ${width}): ${detail}`);
  }
  const describe = (el) => `${el.tagName.toLowerCase()} “${(el.getAttribute("aria-label") || el.innerText || el.getAttribute("placeholder") || "").replace(/\s+/g, " ").trim().slice(0, 60)}”`;
  // Inside a part that scrolls sideways on purpose (a table, a board), being past the edge is not being lost. Hidden overflow does not count.
  const reachable = (el) => {
    for (let parent = el.parentElement; parent; parent = parent.parentElement) {
      const overflow = getComputedStyle(parent).overflowX;
      if (overflow === "auto" || overflow === "scroll") return true;
    }
    return false;
  };
  for (const el of document.querySelectorAll("button, a[href], input, select, textarea, h1, h2, h3, th, label, [role=tab]")) {
    // The canvases (workflow, graph, organisation) are panned, so what is outside them is only not in view yet.
    if (el.closest("[role=application], .sr-only, [data-node]")) continue;
    const box = el.getBoundingClientRect();
    const style = getComputedStyle(el);
    if (box.width === 0 || box.height === 0 || style.visibility === "hidden") continue;
    if (box.right > width + 1 && !reachable(el)) problems.push(`outside the window: ${describe(el)}`);
    if (el.matches("button, th, [role=tab], h1, h2, h3") && style.textOverflow !== "ellipsis" && style.overflowX !== "visible" && el.scrollWidth > el.clientWidth + 2) {
      problems.push(`cut at the side: ${describe(el)}`);
    }
    if (el.matches("button, [role=tab]") && style.overflowY !== "visible" && style.webkitLineClamp === "none" && el.scrollHeight > el.clientHeight + 4) {
      problems.push(`cut at the bottom: ${describe(el)}`);
    }
  }
  // A screen uses its window (docs/design-system.md): its body is as wide as its scroller, and every block in it as wide as the body.
  // Text that is read, and controls that are as wide as their words, are left as they are.
  for (const body of document.querySelectorAll("[data-page]")) {
    const style = getComputedStyle(body);
    const room = body.parentElement.clientWidth;
    if (room === 0) continue;
    if (body.getBoundingClientRect().width < room - 1) problems.push(`wasted space: the screen is ${Math.round(body.getBoundingClientRect().width)} wide in ${room}`);
    // A body that is itself a grid or a row shares its width between its blocks, so no one of them is expected to take it.
    if (style.display === "grid" || (style.display === "flex" && style.flexDirection === "row")) continue;
    const inner = body.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
    for (const block of body.children) {
      const its = getComputedStyle(block);
      const box = block.getBoundingClientRect();
      if (box.width === 0 || box.height === 0) continue;
      if (its.display.startsWith("inline") || ["absolute", "fixed"].includes(its.position) || block.matches("p, button, a, label, dialog")) continue;
      if (box.width < inner * 0.9) problems.push(`wasted space: ${block.tagName.toLowerCase()} “${block.innerText.replace(/\s+/g, " ").trim().slice(0, 40)}” is ${Math.round(box.width)} wide in ${Math.round(inner)}`);
    }
  }
  const text = document.body.innerText;
  // `{{…}}` is a workflow template written for the person; a single pair of braces around a name is a placeholder left unfilled.
  const raw = text.replace(/\{\{[^}]*\}\}/g, "").match(/\{[A-Za-z_]\w*\}/);
  if (raw) problems.push(`a placeholder on screen: ${raw[0]}`);
  const key = text.match(/\b(?:said|reason)\.[A-Za-z_]+_[0-9a-f]{6}\b/);
  if (key) problems.push(`a message key on screen: ${key[0]}`);
  return [...new Set(problems)];
}
