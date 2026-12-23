#!/usr/bin/env bash
# Clipboard history. Contents stay in the session's private memory (XDG_RUNTIME_DIR): nothing is
# written to disk and everything is gone at logout.
#   clip.sh watch | list | paste ID MODS ADDRESS | forget ID | clear
set -euo pipefail
umask 077
dir=$XDG_RUNTIME_DIR/vanta-clip-$WAYLAND_DISPLAY
mkdir -p "$dir"; cd "$dir"
keep=40 total=$((24 * 1024 * 1024)) largest=$((8 * 1024 * 1024))

# One JSON line per entry: a short text is enough for the list.
describe() {
  case $1 in
    *.png) jq -cn --arg id "$1" --arg path "$PWD/$1" '{id: $id, image: $path, text: "Image"}' ;;
    *) head -c 400 "$1" | iconv -c -t UTF-8 | jq -cRs --arg id "$1" '{id: $id, text: (gsub("\\s+"; " ") | ltrimstr(" "))}' ;;
  esac
}
prune() {
  local n=0 sum=0 size f
  while IFS= read -r f; do
    size=$(stat -c %s "$f"); n=$((n + 1)) sum=$((sum + size))
    if ((n > keep || sum > total)); then rm -f -- "$f"; printf '{"forget":"%s"}\n' "$f"; fi
  done < <(ls -t -- *.txt *.png 2>/dev/null)
}

case ${1:-} in
  watch) exec setpriv --pdeathsig TERM wl-paste --watch "$OLDPWD/linux/clip.sh" store ;;
  store)
    # Password managers mark what they copy; that and an emptied clipboard are never kept.
    [[ ${CLIPBOARD_STATE:-data} == data ]] || exit 0
    types=$(wl-paste --list-types 2>/dev/null) || exit 0
    grep -qi 'passwordManagerHint' <<< "$types" && exit 0
    if grep -qiE '^(text/plain|UTF8_STRING|STRING|TEXT)' <<< "$types"; then type=text ext=txt
    elif grep -qx 'image/png' <<< "$types"; then type=image/png ext=png
    else exit 0; fi
    tmp=$(mktemp ./tmp.XXXXXX); trap 'rm -f "$tmp"' EXIT
    wl-paste --no-newline --type "$type" 2>/dev/null | head -c $((largest + 1)) > "$tmp" || true
    size=$(stat -c %s "$tmp")
    ((size > 0 && size <= largest)) || exit 0
    [[ $ext == png ]] || grep -q '[^[:space:]]' "$tmp" || exit 0
    # The same content copied twice is one entry, moved to the top.
    name=$(sha256sum < "$tmp" | cut -c1-24).$ext
    mv -f "$tmp" "$name"; touch "$name"
    describe "$name"; prune ;;
  list) for f in $(ls -tr -- *.txt *.png 2>/dev/null); do describe "$f"; done ;;
  paste)
    [[ ${2:-} =~ ^[0-9a-f]{24}\.(txt|png)$ && -f $2 && ${3:-} =~ ^[A-Z\ ]*$ && ${4:-} =~ ^(0x[0-9a-f]+)?$ ]] || exit 2
    if [[ $2 == *.png ]]; then wl-copy --type image/png < "$2"; else wl-copy < "$2"; fi >/dev/null 2>&1
    [[ -n $4 ]] || exit 0
    # A window only receives the clipboard once it has the keyboard back from the bar.
    hyprctl eval "hl.dispatch(hl.dsp.focus({window=\"address:$4\"}))" >/dev/null; sleep .06
    hyprctl eval "hl.dispatch(hl.dsp.send_shortcut({mods=\"$3\",key=\"V\",window=\"address:$4\"}))" >/dev/null ;;
  forget) [[ ${2:-} =~ ^[0-9a-f]{24}\.(txt|png)$ ]] || exit 2; rm -f -- "$2" ;;
  clear) rm -f -- *.txt *.png; wl-copy --clear ;;
  *) exit 2 ;;
esac
