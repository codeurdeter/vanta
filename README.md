# Vanta

Independent browser workspace for Chrome. Uses existing Chrome, native windows and the compositor, not an embedded web renderer. For Linux with Hyprland and Quickshell. Personal Wayblue setup is maintained separately at https://github.com/codeurdeter/vantaos.

## Developer preview

Install Chrome, Python 3, Rust (to build `service/`), Hyprland >=0.57, Quickshell, Font Awesome 6 Free (icons), jq and wl-clipboard. Load `extension/` unpacked at chrome://extensions (Developer mode), copy its ID, then run `./linux/start.sh ID`. The optional Linux rule in linux/hyprland-vanta.lua requests client-only fullscreen. Review and include it in your own config.

Pins, local page groups, split/merge, mute, discard and undo are provided by the service and the extension. The bar uses event-driven browser state and debounced compositor events with a periodic recovery check. The sidebar uses a recycled `ListView` for long tab lists, asynchronous favicons and a debounced event stream. No Chrome binary, account credentials or private keys are bundled. Do not claim performance or GUI compatibility before real-device tests. Native Messaging and signed packages are future work; the current local bridge uses a session token and extension identity.

The bar talks to the compositor over its own socket, so switching windows starts no program; on the laptop above the compositor changes focus about 2.4 ms after the key press. Notifications are drawn inside the bar (stop any other notification daemon), and the clipboard history lives in the session's private memory only. The "Go to…" field also searches the Chrome history, read locally by `linux/history.py`, and shows Google proposals: what is typed there is sent to Google, as in Chrome's address bar. Floating pages, empty numbered places and pins are kept in the session file and restored. `linux/logic.js` holds the pure logic and is covered by `tests/test_logic.js`.

`service/` is a small Rust program that does everything outside of the drawing: the link with Chrome, the light, the state of the system, the icons of programs that run without a window (left of the battery). `linux/start.sh` builds it the first time; after a change, `cargo build --release --locked` in that folder.

Any tab or window can be put at the bottom of the bar: the window itself, seen through a hole of the bar, so it is used like any other. Its row stays in the list, marked with a small screen. A page moves without reloading into a Chrome window without tabs, the only kind that may be narrow. What plays has its controls under its own row, for each page and each program. For that the extension may run a small function in the web pages that make sound: it reads and changes their volume, plays, pauses and moves, and reads nothing else.

Pages shown together are drawn in the bar as they are on the screen, one cell each.

"Ask Claude" needs an installed Claude Code and sends the question to Anthropic. The phone panel uses KDE Connect when it is installed.

## Current limitations

Vanta is a developer preview, not a finished browser or a production-ready release. It is used daily on one laptop (Dell Latitude 5400, Hyprland 0.57) and has not been tried on other hardware or with several screens. The current bridge is loopback HTTP with per-session UI token and extension-origin checks; Native Messaging is the planned production transport. Chrome must be installed separately. No installer, signed release or Chrome Web Store listing exists yet.

## Tests

`node --test tests/test_tiling.js tests/test_logic.js`, `cargo test --release` in `service/`, and `python3 tests/test_bridge.py` once the service is built (OpenSSL required, and port 9999 free).
