#!/usr/bin/env bash
# GPU Whisper (cpp) or sherpa Nemotron as the ears on every marked test copy.
# usage: engine-board.sh cpp|nemotron   (words files cached in samples/autopilot/work/)
source "$(dirname "$0")/common.sh"
for t in "$A"/copies/*-truth.txt; do
  b=${t%-truth.txt}; n=$(basename "$b"); w=$(wav16 "$(ls "$b".* | grep -v truth)"); f="$A/work/$n.$1.words"
  if [ ! -s "$f" ]; then
    if [ "$1" = cpp ]; then "$HOME/.local/share/autopilot-whisper/bin/python" -I "$SPIKE/whisper-words.py" "$w" --engine cpp
    else "$HOME/.local/share/sherpa/venv/bin/python" -I "$SPIKE/sherpa-words.py" "$w" --engine "$1"; fi > "$f.tmp" 2> "$f.log" && mv "$f.tmp" "$f"
  fi
  r=$("$SPIKE/target/release/autopilot-spike" --song "$A/songs/${n%%_*}.txt" --wav "$w" --words "$f" --truth "$t" --predict --quiet $([ "$1" = cpp ] && echo --bursts) 2>&1)
  printf "%-17s %-34s | %s\n" "$n" "$(grep 'changes made' <<<"$r")" \
    "$(awk '/^ *[0-9.]+s +[0-9]+ /{printf "%s ", ($0~/missed/?"miss":$4)}' <<<"$r")"
  tail -1 "$f.log"
done
