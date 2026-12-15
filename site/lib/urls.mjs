// Every page of the site is a folder with an index.html, and every link between pages is relative, so the same files work at
// https://ranzip.com/, at https://luispeixoto.github.io/ranzip/ and from a local server. Page paths are written from the
// root of the site, with a trailing slash: "" (the home page), "pt-br/", "docs/work/".

/** What to put before a site path to reach it from the page `pagePath`: "./" at the root, "../" one folder down, and so on. */
export function rootPrefix(pagePath) {
  const depth = pagePath.split("/").filter(Boolean).length;
  return depth === 0 ? "./" : "../".repeat(depth);
}

/** The link from the page `from` to the site path `to` ("assets/a.css", "docs/work/#plan", ""). */
export function href(from, to) {
  return rootPrefix(from) + to;
}

/**
 * Where a relative link found in the page `from` leads, as a site path, or null when it leaves the site
 * (a scheme, a "//" address, a mailto) or goes up out of the root.
 */
export function resolveLink(from, link) {
  if (/^([a-z][a-z0-9+.-]*:|\/\/)/i.test(link)) return null;
  const [pathPart, hash = ""] = link.split("#");
  const query = pathPart.indexOf("?");
  const path = query < 0 ? pathPart : pathPart.slice(0, query);
  if (!path) return { path: from, hash };
  const base = path.startsWith("/") ? [] : from.split("/").filter(Boolean);
  for (const part of path.split("/")) {
    if (part === "" || part === ".") continue;
    if (part === "..") {
      if (!base.length) return null;
      base.pop();
    } else base.push(part);
  }
  const joined = base.join("/");
  return { path: joined && path.endsWith("/") ? joined + "/" : joined, hash };
}
