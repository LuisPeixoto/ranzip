# ADR-0108: The application and a browser inside the sandbox

Status: accepted (Phase 25). Related: [ADR-0103](0103-permissions-without-interruption.md), [ADR-0104](0104-isolating-commands-on-windows.md),
[ADR-0106](0106-an-isolated-preview-of-the-screens.md).

## Context

Phase 22 showed that a green test suite proves little: the interface of a built system did not work until a person opened it. Agents could not
start the system they built (no network in the sandbox, not even the loopback, and no process outlived one command) or look at it in a browser.
Letting them do so opens a door in the sandbox, so it is decided and reviewed here.

## Decision

1. **One port of the loopback, nothing else.** The sandbox of a command stays `(deny network*)`. For the application and the browser of a work
   it gains exactly two rules: bind and accept on `localhost:P`, and connect to `localhost:P`, where `P` is picked by Ranzip and handed to the
   program in `PORT` and `HOST=127.0.0.1`. No other port, no LAN, no internet, no DNS. This is enforced on macOS (Seatbelt). On Linux and Windows
   the application and browser tools are **not offered**, with the reason said, until an equivalent confinement exists; nothing is weakened.
2. **The application is a confined process that outlives a call**, in its own process group: one per work, its output in a bounded ring, SIGTERM then
   SIGKILL, ended at the end of the round, on stop and discard, after 15 idle minutes and on drop. The program and arguments are given as an
   argument list (never a shell line) and may name only programs that `exec.run` would accept inside the copy.
3. **The browser is Chrome, Chromium or Edge driven over `--remote-debugging-pipe`** (file descriptors, no socket), in the same confinement and a
   throwaway profile in the work's state folder. Three layers keep it to the application: the sandbox (one port), a dead proxy plus
   `--host-resolver-rules` mapping everything but `127.0.0.1` to nothing, and a DevTools `Fetch` interception that fails every request that is not
   the application's origin (`data:` and `blob:` allowed). `--no-sandbox` is used only because the browser runs inside ours.
4. **The model never sends JavaScript.** Ranzip's scripts run in an isolated world of the page and tag controls; the model names controls by the
   words on them (`browser.act`), and what it reads back (text, controls, console errors, failed requests) is capped and shown as data.
5. **A right of its own.** Everything above needs `exec:browser` in the access the person approved, and an envelope lifts the questions only in the
   contained mode. Without it every call asks, and a person can approve one call at a time.
6. **A browser profile that Chrome cannot make on a read-only temporary folder** needs two narrow additions on macOS, for the lock directory Chrome
   makes in the system's temporary folder (`com.google.Chrome…`, `org.chromium.Chromium…`, `com.microsoft.Edge…`): write access to that one
   pattern and a unix socket there. The profile of a browser also keeps `mach-lookup` open (the browser needs system services); a command's profile
   does not.

## Security review

| Threat | What stops it | Test |
|---|---|---|
| The application connects to the internet or a LAN host | Seatbelt denies every outbound connection except `localhost:P` | `confine.rs` (macOS): connect out refused |
| The application or a script reaches another service on the same computer (a database on 127.0.0.1) | Only port `P` is allowed, so other loopback ports are refused | `confine.rs`, `real.rs`: a listener on another port is refused |
| The application listens on another port or on `0.0.0.0` | Binding is allowed on `localhost:P` only | `confine.rs` |
| The page makes the browser call an outside host or `file://` | The sandbox, the dead proxy and the resolver rules each refuse it; the `Fetch` guard watches the page's own target and is tested alone (popups and workers are covered by the other three, see risk 6) | `session.rs`, `real.rs` (real Chrome: leak refused, including another loopback port) |
| The page runs scripts that read the controls the model sees | Ranzip's scripts live in an isolated world; the model's text is data | `real.rs` |
| The model starts a browser or an app it was not allowed | `exec:browser` is a right of its own; no right, no tool, no start. A browser or command used as a *proof* needs the same right (`exec:browser`, `exec:workspace`) in the envelope and only runs where the system confines commands | `envelope.rs`, `policy.rs`, `real.rs`, `proofs.rs` refusals |
| A leftover process keeps running | Process group, idle limit, end of round, stop, discard, drop; `stop_under` in the tests | `real.rs` |
| Chrome writes outside the work | The profile is under the work's state folder; the only extra write is the lock pattern above | `confine.rs` |
| The system has no confinement | The tools are not offered and say why | `real.rs`, `tools.rs` |

**Residual risks, said plainly.** (1) The browser runs with `--no-sandbox` inside our sandbox: a flaw in Chrome's renderer is contained only by
ours. (2) The browser's profile keeps `mach-lookup` open on macOS, so it can ask system services; it still has no network but the one port and
writes only in its own folder. (3) A program the agent names runs confined, but it is still code an agent chose: it can read what `exec.run` can
read in the copy. (4) Linux and Windows get none of this until they have a confinement that can keep one port. (5) On macOS every confined program may ask the DNS service (`com.apple.dnssd.service`), which resolves on its behalf: a name looked up can carry a few bytes out. Nothing connects; it is a known covert channel of the existing confinement, kept because programs fail to start without it. (6) The `Fetch` guard is enabled on the browser's first page only; a popup, a worker or an out-of-process frame is held by the sandbox, the proxy and the resolver rules, not by the guard. (7) The pattern that lets a browser make its lock folder in the temporary folder also matches the folders of the person's own Chrome there. (8) The application's port is chosen, released and then bound by the program: another process that takes it in between would be talked to by the browser, which can reach that port.
