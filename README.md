# Vanta

A sidebar that makes one workspace out of Google Chrome and the windows of a Linux desktop. The tabs of Chrome, the terminals, the games and everything else are rows of one list; the pages stay ordinary Chrome windows, placed by the compositor. For Hyprland (0.57 or later). The personal Fedora setup built around it is at https://github.com/codeurdeter/vantaos.

## Folders

| | |
|---|---|
| `src/bar/` | the bar: `logic.rs`, `find.rs`, `guess.rs` and `place.rs` (its decisions), `bar.rs` and `act.rs` (what it knows and does), `view.rs`, `pages.rs`, `power.rs` and `ui.rs` (what is shown), `run.rs` (its loop) |
| `src/screen/` | its surfaces on the screen: pictures, letters, icons, keyboard and pointer |
| `src/chrome/` | the link with the extension, the settings, the history, the packing of the extension |
| `src/system/` | the computer, one file for each thing: light, tray icons, files, clipboard, Wi-Fi, phone, battery, questions to Claude |
| `extension/` | the Chrome extension: tells the open tabs, carries out the orders of the bar |
| `tests/` | the ones of the extension; the others are beside what they check |

All of `src/` is one Rust program, `vanta`. Its words are listed at the top of `src/main.rs`.

## Start

1. Install Chrome, Rust, Hyprland and wl-clipboard.
2. Load `extension/` at chrome://extensions (Developer mode, "Load unpacked") and copy its ID.
3. Inside Hyprland: `cargo run --release -- start ID`. The ID is remembered.

To hide Chrome's own tab strip without covering the bar, ask Hyprland for a full screen that only Chrome sees:

```lua
hl.window_rule({name="vanta-chrome-content", match={class="^(google-chrome|google-chrome-stable)$",initial_title=".*Google Chrome.*"}, tile=true, fullscreen_state="0 2", sync_fullscreen=false})
```

## What it does with your data

- The link between the bar and Chrome only exists on this computer (127.0.0.1) and only answers to the identity of the extension.
- "Go to…" reads the Chrome history on the disk and sends it nowhere. It also shows Google proposals: what is typed there is sent to Google, as in Chrome's own address bar. "Ask Claude" needs an installed Claude Code and sends the question to Anthropic.
- What is chosen in "Go to…" is remembered with the letters typed for it (`~/.local/state/vanta/choices.json`, readable by you only), so that it comes first the next time. Searches are not, unless one was preferred to the first row. Delete the file to forget.
- The extension has the right to change the Chrome history for one thing: taking out its own empty page, the one that waits out of sight for the next search.
- The clipboard history stays in the private memory of the session and is gone at logout. What a password manager copies is never kept.
- In web pages that make sound, the extension runs a small function that reads and changes their volume, plays, pauses and moves, and reads nothing else.
- Notifications are drawn by the bar: stop any other notification program. The phone panel uses KDE Connect when it is installed.

## State

A developer preview, used every day on one laptop (Dell Latitude 5400) and not tried on other hardware or with several screens. No installer, no signed release, nothing on the Chrome Web Store.

## Slow moments

`VANTA_SLOW=1` makes the bar print every turn that takes longer than this many milliseconds, and what it was busy with.

## Tests

`node --test tests/*.js` and `cargo test`, with openssl installed. The rules of the bar are checked against `src/bar/rules.jsonl`: made-up screens, each with its right answer.

The icons are from [Lucide](https://lucide.dev) (ISC licence, `src/screen/icons.LICENSE.txt`); `tools/icons.py` makes the small font that holds them.
