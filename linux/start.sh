#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
[[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]] || { echo 'Start inside Hyprland.' >&2; exit 1; }
for cmd in python3 hyprctl od; do command -v "$cmd" >/dev/null || { echo "Missing: $cmd" >&2; exit 1; }; done
qs=$(command -v qs || command -v quickshell)
# The program behind the bar: installed next to it, or built here from the sources.
export VANTA_SERVICE=
for f in "$root/bin/vanta-service" "$root/service/target/release/vanta-service"; do [[ -x $f ]] && { VANTA_SERVICE=$f; break; }; done
if [[ -z $VANTA_SERVICE ]]; then
  command -v cargo >/dev/null || { echo 'Missing: vanta-service. Install Rust, then start again: it is built the first time.' >&2; exit 1; }
  (cd "$root/service" && cargo build --release --locked) >&2
  VANTA_SERVICE=$root/service/target/release/vanta-service
fi
data=${XDG_CONFIG_HOME:-$HOME/.config}/vanta
install -d -m700 "$data"
if [[ $# -eq 1 && "$1" =~ ^[a-p]{32}$ ]]; then
  printf '%s\n' "$1" > "$data/extension-id"
  export VANTA_BRIDGE_ROOT="$data"
elif [[ $# -eq 0 && -n ${VANTA_BRIDGE_ROOT:-} && -s "$VANTA_BRIDGE_ROOT/extension-id" ]]; then
  :
elif [[ $# -eq 0 && -s "$data/extension-id" ]]; then
  export VANTA_BRIDGE_ROOT="$data"
else
  echo 'Usage: ./linux/start.sh CHROME_EXTENSION_ID' >&2; exit 2
fi
# Open pages and their places, to find them again after a restart.
install -d -m700 "${XDG_STATE_HOME:-$HOME/.local/state}/vanta"
export VANTA_KEEP_FULLSCREEN=${VANTA_KEEP_FULLSCREEN:-1}
export VANTA_SETTINGS_PATH="$data/settings.json"
export VANTA_UI_TOKEN=$(od -An -N32 -v -tx1 /dev/urandom | tr -d ' \n')
# The compositor closes its socket after every answer, which Quickshell reports as an error.
export QT_LOGGING_RULES="quickshell.io.socket.warning=false${QT_LOGGING_RULES:+;$QT_LOGGING_RULES}"
exec "$qs" -p "$root/linux/shell.qml"
