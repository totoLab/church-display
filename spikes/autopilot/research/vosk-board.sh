#!/usr/bin/env bash
# Vosk follower (small model + the song's word list, --predict) on every marked recording.
# Extra arguments go to the spike. Needs a release build (README: VOSK_LIB_DIR).
source "$(dirname "$0")/common.sh"
run() {  # song audio truth
  "$SPIKE/target/release/autopilot-spike" --model "$MODEL" --song "$A/songs/$1.txt" --wav "$(wav16 "$2")" \
    --truth "$3" --predict --quiet "${@:4}" 2>&1 | awk -v n="$(basename "${2%.*}")" '
    /^ *[0-9.]+s +[0-9]+ +-?[0-9.]+s/ { d=$4; sub(/s/,"",d); d=d+0; s+=(d<0?-d:d); k++ }
    /changes made/ { printf "%-40s %-34s mean |delta| %.1f s\n", substr(n,1,40), $0, (k?s/k:0) }'
}
for n in "${!REF[@]}"; do run "$n" "${REF[$n]}" "${REF_TRUTH[$n]}" "$@"; done
for t in "$A"/copies/*-truth.txt; do b=${t%-truth.txt}; run "$(basename "$b" | cut -d_ -f1)" "$(ls "$b".* | grep -v truth)" "$t" "$@"; done
