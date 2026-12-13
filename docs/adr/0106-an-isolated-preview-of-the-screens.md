# ADR-0106: An isolated preview of the screens

Status: accepted (Phase 24). Related: [ADR-0105](0105-requirements-and-screens-before-code.md).

## Context

The UX designer writes the screens of a new system as HTML files in `docs/screens/` of a work's copy. The person must click through them inside the app before Start. Those files were written by a
model that read the person's attachments and other untrusted text: they must be treated as hostile. Shown in the app's own window, a page could run script with the app's IPC, read the app's data or
call out to the network.

## Decision

1. **No script.** The screens are HTML and CSS, linked to each other by plain links. A screen with a `<script>`, an event attribute (`onclick=…`) or a `javascript:` link is refused when the stage is
   checked, and the preview could not run it anyway (3).
2. **A protocol of its own**, `ranzip-preview://<work>/<file>` (`http://ranzip-preview.localhost/<work>/<file>` on Windows), answers only for files under `docs/screens/` of that work's copy. The path is
   resolved by a pure function: no `..`, no absolute path, no backslash, no hidden part, no symbolic link anywhere on the way (`docs` itself included), only `html`, `css`, `svg`, `png`, `jpg`, `jpeg`, `webp`, `gif`
   and `md` (the index, served as plain text), and at most 5 MB a file. A page, style sheet or drawing is checked again as it is when it is served, so a file changed after the review is
   refused when it now holds a script or loads something from outside.
3. **Every answer carries its own Content Security Policy:** `default-src 'none'; style-src 'unsafe-inline' <the protocol>; img-src <the protocol> data:; font-src <the protocol>; script-src 'none';
   object-src 'none'; form-action 'none'; base-uri 'none'; sandbox`, and `X-Content-Type-Options: nosniff`. Nothing can be fetched from the network; a form cannot be sent; the `sandbox` directive
   keeps a page sandboxed even if it were opened outside the frame. There is no `frame-ancestors`: the protocol is served only inside the app's own window, so no other page can frame it, and
   naming the app's origin would differ on each system.
4. **The frame is sandboxed** with no permission at all (`sandbox=""`): no script, no same origin, no forms, no pop-ups, no navigation of the app. The page has an opaque origin, so it cannot reach the
   window around it, its storage or the IPC of Tauri. Links inside the frame move the frame only.
5. **The app's own policy** gains only `frame-src` for the protocol. Nothing else changes.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| A screen runs script | Refused by the stage check; `script-src 'none'` in the answer; `sandbox` without `allow-scripts` | `design.rs` check tests; protocol header test |
| A screen calls the app (IPC) | Opaque origin of a sandboxed frame; no script at all | — (stated; the frame has no script to call it with) |
| A screen loads from the network | `default-src 'none'`; images and styles only from the protocol or `data:` | protocol header test |
| A path reads other files | Pure resolution with the refusals of (2), and the real path must stay under `docs/screens/` | protocol path tests (`..`, absolute, backslash, link out, wrong extension, too big) |
| A screen reads another work's screens | Each request names a work; a link to another work's path is answered for that work only if it exists, and it is that work's own screens, which the person can open anyway | — |

**Residual risk.** CSS can still make a page look like part of the app inside its frame; the frame has a visible border and a caption saying it is a preview. The engine of the web view is the
operating system's: a flaw in its sandbox is a flaw here.
