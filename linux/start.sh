#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
root=$PWD
[[ -n ${HYPRLAND_INSTANCE_SIGNATURE:-} ]] || { echo 'Start inside Hyprland.' >&2; exit 1; }
for cmd in python3 hyprctl; do command -v "$cmd" >/dev/null || { echo "Missing: $cmd" >&2; exit 1; }; done
qs=$(command -v qs || command -v quickshell)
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
export VANTA_BRIDGE_SCRIPT="$root/core/bridge.py"
export VANTA_UI_TOKEN=$(python3 -c 'import secrets; print(secrets.token_hex(32))')
# The compositor closes its socket after every answer, which Quickshell reports as an error.
export QT_LOGGING_RULES="quickshell.io.socket.warning=false${QT_LOGGING_RULES:+;$QT_LOGGING_RULES}"
exec "$qs" -p "$root/linux/shell.qml"
