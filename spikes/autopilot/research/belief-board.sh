#!/usr/bin/env bash
# Rules (--bursts) vs belief filter on the marked copies with cached GPU-Whisper words.
# usage: belief-board.sh [rules|belief]   (BELIEF="gain=6,..." tunes the filter)
# MELODY=1: also follow the melody against the song's reference (refalign.py --dump, cached in work/NAME.mel),
#   used as BELIEF says: mel=W (evidence weight), melpace=1 (melody drives the drift in silences).
# ONLY=REGEX: only copies whose name matches (e.g. the held-out ones).
source "$(dirname "$0")/common.sh"
mode=${1:-belief}; flags=(--predict --bursts); [ $mode = belief ] && flags=(--belief)
for t in "$A"/copies/*-truth.txt; do
  b=${t%-truth.txt}; n=$(basename "$b"); s=${n%%_*}; mel=()
  [ -n "$ONLY" ] && ! [[ $n =~ $ONLY ]] && continue
  if [ -n "$MELODY" ]; then
    m=$A/work/$n.mel
    [ "$m" -nt "$SPIKE/refalign.py" ] || python3 "$SPIKE/refalign.py" "${REF[$s]}" "${REF_TRUTH[$s]}" "$(ls "$b".* | grep -v truth)" \
      --sections --song "$A/songs/$s.txt" --dump "$m" > /dev/null
    mel=(--melody "$m")
  fi
  "$SPIKE/target/release/autopilot-spike" --song "$A/songs/${n%%_*}.txt" --wav "$A/work/$n.wav" --words "$A/work/$n.${ENGINE:-cpp}.words" --truth "$t" --quiet "${flags[@]}" "${mel[@]}" 2>&1 |
    awk -v n="$n" '/^ *[0-9.]+s +[0-9]+ +-?[0-9.]+s/ {d=$4; sub(/s/,"",d); d+=0; if (d<0) d=-d; if (d<=5) w5++}
      /changes made/ {split($1,a,"/"); made=a[1]; tot=a[2]; split($0,x," "); wrong=$4}
      /wrong slide/ {sh=$5}
      END {printf "%-18s made %s/%s  within5 %d  wrong %s  share %s\n", n, made, tot, w5, wrong, sh}'
done | tee /dev/stderr | awk '{split($3,a,"/"); m+=a[1]; t+=a[2]; w5+=$5; wr+=$7; s+=$9} END {printf "TOTAL made %d/%d within5 %d wrong %d mean share %.1f%%\n", m, t, w5, wr, s/NR}'
