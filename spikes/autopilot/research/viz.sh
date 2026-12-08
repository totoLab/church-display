#!/usr/bin/env bash
# Replay page for every marked copy: pick the copy, engine (Whisper GPU / Nemotron), melody and BELIEF settings in the page.
# usage: viz.sh   then open http://localhost:8765   (words files: engine-board.sh; melody files: MELODY=1 belief-board.sh)
source "$(dirname "$0")/common.sh"
exec python3 "$SPIKE/viz.py" --data "$A" --spike "$SPIKE/target/release/autopilot-spike"
