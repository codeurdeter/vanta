#!/usr/bin/env bash
# Files and projects for the "Open" list, one JSON object per line. Nothing is indexed or kept.
#   find.sh projects | files WORDS | open PATH
set -euo pipefail
cd "$HOME"
rows() { jq -cR --arg home "$HOME/" --argjson project "$1" 'select(length > 0) | split("/") as $p | {name: $p[-1], path: ($home + .), place: ($p[:-1] | join("/")), project: $project}'; }
# Hidden folders, dependencies and the network drive are left out.
skip=(-name '.*' -o -name node_modules -o -name __pycache__ -o -name target -o -name drive)
case ${1:-} in
  projects)
    { find . -maxdepth 2 -mindepth 2 -type d \( -path './projects/*' -o -path './Projects/*' \) ! -name '.*' -printf '%P\n'
      find . -mindepth 1 -maxdepth 4 \( -name .git -prune -printf '%h\n' -o -name drive -prune -o -name node_modules -prune -o -name '.*' -prune \) | sed 's|^\./||'
    } 2>/dev/null | grep -vx '\.' | sort -u | head -200 | rows true ;;
  files)
    words=${2:?}; [[ ${#words} -ge 2 ]] || exit 0
    # Every word must be in the name; the shortest names are the closest ones.
    args=(); for w in $words; do args+=(-iname "*$(sed 's/[][*?\\]/\\&/g' <<< "$w")*"); done
    timeout 2 find . -mindepth 1 -maxdepth 7 \( "${skip[@]}" \) -prune -o "${args[@]}" -printf '%P\n' 2>/dev/null | head -400 | awk -F/ '{print length($NF) "\t" $0}' | sort -n | cut -f2- | head -8 | rows false || true ;;
  open)
    [[ -e ${2:-} ]] || exit 1
    if [[ ${3:-} == project ]] && command -v code >/dev/null; then exec code "$2"; else exec xdg-open "$2"; fi ;;
  *) exit 2 ;;
esac
