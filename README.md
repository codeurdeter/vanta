# Vanta

Independent browser workspace for Chrome. Uses existing Chrome, native windows and the compositor, not an embedded web renderer. Linux Hyprland + Quickshell; Windows WPF AppBar prototype with optional GlazeWM. Personal Wayblue setup is maintained separately at https://github.com/codeurdeter/vantaos.

## Developer preview

Install Chrome and Python 3; on Linux also Hyprland >=0.57 and Quickshell. Load `extension/` unpacked at chrome://extensions (Developer mode), copy its ID, then run `./linux/start.sh ID` or `powershell.exe -STA -File .\windows\start.ps1 -ExtensionId ID`. The optional Linux rule in linux/hyprland-vanta.lua requests client-only fullscreen. Review and include it in your own config. Windows native Chrome UI remains visible; the opt-in test-fake-fullscreen.ps1 experiment is not a production feature.

Pins, local page groups, split/merge, mute, discard and undo are provided by the shared core and extension. Linux uses event-driven browser state and debounced compositor events with a periodic recovery check. Windows is experimental. No Chrome binary, account credentials or private keys are bundled. Do not claim performance or GUI compatibility before real-device tests. Native Messaging and signed packages are future work; the current local bridge uses a session token and extension identity.

## Tests

`node --test tests/test_tiling.js`, `python3 tests/test_bridge.py` (OpenSSL required). CI also checks Python/JS and shell syntax.
