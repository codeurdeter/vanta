#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
case "${1:-}" in toggle|url|night|pane|merge|search|split|close|settings|keys) ;; *) exit 2;; esac
qs=$(command -v qs || command -v quickshell)
exec "$qs" -p "$PWD/linux/shell.qml" ipc call vanta "$1"
