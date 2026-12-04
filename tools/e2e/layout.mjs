// What the layout scenario looks for on a screen: runs inside the page, so it is written without anything from outside it.

/** Problems of the screen that is shown: it scrolls sideways, something is outside the window or cut, or text that skipped the catalogue. */
export function layoutProblems() {
  const problems = [];
  const width = window.innerWidth;
  const page = document.documentElement.scrollWidth;
  if (page > width + 1) {
    // Say what reaches furthest, so the fix does not start with a search: the outermost elements that stick out of the window.
    const wide = [...document.body.querySelectorAll("*")]
      .filter((el) => el.getBoundingClientRect().right > width + 1 && !el.closest(".sr-only"))
      .filter((el) => !el.parentElement || el.parentElement.getBoundingClientRect().right <= width + 1 || getComputedStyle(el.parentElement).overflowX === "visible")
      .slice(0, 3)
      .map((el) => `${el.tagName.toLowerCase()}.${String(el.className).split(/\s+/).slice(0, 4).join(".")} to ${Math.round(el.getBoundingClientRect().right)}`);
    problems.push(`the page scrolls sideways (${page} wide in a window of ${width}): ${wide.join("; ") || "no element found"}`);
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
  const text = document.body.innerText;
  // `{{…}}` is a workflow template written for the person; a single pair of braces around a name is a placeholder left unfilled.
  const raw = text.replace(/\{\{[^}]*\}\}/g, "").match(/\{[A-Za-z_]\w*\}/);
  if (raw) problems.push(`a placeholder on screen: ${raw[0]}`);
  const key = text.match(/\b(?:said|reason)\.[A-Za-z_]+_[0-9a-f]{6}\b/);
  if (key) problems.push(`a message key on screen: ${key[0]}`);
  return [...new Set(problems)];
}
