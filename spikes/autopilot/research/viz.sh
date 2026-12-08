#!/usr/bin/env bash
# Trace one marked copy with the belief follower and serve it in the browser.
# usage: viz.sh [COPY]   e.g. viz.sh 371_rec304_2142     (no args: list the copies). The page plays the recording.
source "$(dirname "$0")/common.sh"
[ -n "$1" ] || { ls "$A"/copies/*-truth.txt | xargs -n1 basename | sed 's/-truth.txt//'; exit; }
n=$1; T=$A/work/$n.trace.jsonl
"$SPIKE/target/release/autopilot-spike" --song "$A/songs/${n%%_*}.txt" --wav "$A/work/$n.wav" --words "$A/work/$n.${ENGINE:-cpp}.words" \
  --truth "$A/copies/$n-truth.txt" --belief --quiet --trace "$T" | tail -2
exec python3 "$SPIKE/viz.py" "$T" --audio "$A/work/$n.wav"
