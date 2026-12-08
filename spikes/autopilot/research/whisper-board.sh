#!/usr/bin/env bash
# Whisper as the ears (whisper-words.py -> spike --words) on every marked recording, like vosk-board.sh.
# usage: whisper-board.sh MODEL [--ideal] [--step S]   (words files cached in samples/autopilot/work/)
source "$(dirname "$0")/common.sh"
PY=${WHISPER_PY:-$HOME/.local/share/autopilot-whisper/bin/python}
M=$1; shift
EXTRA=("$@"); TAG=$(echo "${EXTRA[*]}" | tr -d ' -')
run() {  # song audio truth
  local w; w=$(wav16 "$2")
  local f="$A/work/$(basename "${2%.*}").$M${TAG:+.$TAG}.words"
  [ -s "$f" ] || "$PY" -I "$SPIKE/whisper-words.py" "$w" --model "$M" "${EXTRA[@]}" > "$f" 2> "$f.log"
  "$SPIKE/target/release/autopilot-spike" --song "$A/songs/$1.txt" --wav "$w" --words "$f" \
    --truth "$3" --predict --quiet 2>&1 | awk -v n="$(basename "${2%.*}")" '
    /^ *[0-9.]+s +[0-9]+ +-?[0-9.]+s/ { d=$4; sub(/s/,"",d); d=d+0; s+=(d<0?-d:d); k++ }
    /changes made/ { printf "%-40s %-34s mean |delta| %.1f s\n", substr(n,1,40), $0, (k?s/k:0) }'
  tail -1 "$f.log"
}
for n in "${!REF[@]}"; do run "$n" "${REF[$n]}" "${REF_TRUTH[$n]}"; done
for t in "$A"/copies/*-truth.txt; do b=${t%-truth.txt}; run "$(basename "$b" | cut -d_ -f1)" "$(ls "$b".* | grep -v truth)" "$t"; done
