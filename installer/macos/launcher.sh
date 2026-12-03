#!/bin/bash
# Entry point of Clickity.app. Asks for a sound pack on first run, remembers it,
# then hands over to the real binary, which keeps running in the background
# (stop it from Activity Monitor, or run: pkill clickity-bin).
DIR="$(cd "$(dirname "$0")" && pwd)"
BIN="$DIR/clickity-bin"
CONF="$HOME/Library/Application Support/Clickity"
PACK_FILE="$CONF/pack-path"
mkdir -p "$CONF"

pack=""
[ -f "$PACK_FILE" ] && pack="$(cat "$PACK_FILE")"

if [ -z "$pack" ] || [ ! -f "$pack" ] || [ "$1" = "--choose" ]; then
  pack="$(osascript -e 'POSIX path of (choose file with prompt "Choose a Mechvibes sound pack (.zip). Do not unzip it." of type {"public.zip-archive"})' 2>/dev/null)"
  [ -z "$pack" ] && exit 0
  printf '%s' "$pack" > "$PACK_FILE"
fi

# Restart cleanly if an older copy is already running.
pgrep -x clickity-bin >/dev/null 2>&1 && pkill -x clickity-bin

if ! "$BIN" "$pack" --check >/dev/null 2>&1; then
  osascript -e 'display alert "Clickity could not load that sound pack" message "Pick a Mechvibes pack .zip (do not unzip it)." as critical' >/dev/null
  rm -f "$PACK_FILE"
  exit 1
fi

exec "$BIN" "$pack"
