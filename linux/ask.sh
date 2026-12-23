#!/usr/bin/env bash
# One question to Claude, read on the standard input; the answer comes as JSON lines.
#   ask.sh ask [SESSION]    SESSION goes on with an earlier question
#   ask.sh where            the folder of these conversations
set -euo pipefail
dir=${XDG_STATE_HOME:-$HOME/.local/state}/vanta/ask
mkdir -p "$dir"; cd "$dir"
[[ ${1:-} == where ]] && { echo "$dir"; exit 0; }
[[ ${1:-} == ask ]] || exit 2
rules='You answer inside the narrow sidebar of a Linux desktop. Be brief and direct: a few short lines, no heading, no table, no preamble. Answer in the language of the question. Search the web only when the answer depends on recent facts.'
more=(); [[ -n ${2:-} ]] && more=(--resume "$2")
# It can only answer and search the web: no files, no commands, none of the settings of the user.
exec "${VANTA_CLAUDE_BIN:-claude}" -p --model sonnet "${more[@]}" --system-prompt "$rules" --tools WebSearch --allowedTools WebSearch \
  --strict-mcp-config --setting-sources "" --disable-slash-commands --output-format stream-json --include-partial-messages --verbose
