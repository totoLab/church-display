#!/usr/bin/env bash
# Live test: record, hear (GPU Whisper), follow the melody and move the slides, all at once, in real time.
# usage: live.sh SONG [AUDIO]
#   SONG   song number with slides in samples/autopilot/songs/SONG.txt (melody needs a marked reference: 127 171 204 371 87)
#   AUDIO  a file fed at real speed instead of the microphone (pipeline check); a marked copy is scored against its marks
# MIC=pulse-source (default: the system's default input), BELIEF=... (default: the best held-out settings, kb T23),
# MELODY=0 words only, OUT=DIR where to keep the run. viz.py's «live» box runs this on the copy picked.
# Ctrl C stops. Everything is kept in samples/autopilot/live/DATE-SONG/ (lyrics, recording: never in git).
source "$(dirname "$0")/common.sh"
song=$1 src=$2
[ -f "$A/songs/$song.txt" ] || { echo "usage: live.sh SONG [AUDIO]   (no $A/songs/$song.txt)" >&2; exit 2; }
out=${OUT:-$A/live/$(date +%Y%m%d-%H%M%S)-$song}; mkdir -p "$out"
raw=$out/audio.raw
export BELIEF=${BELIEF:-mel=0.01,melpace=1,melcue=0.5}

# Recording: 16 kHz mono s16le, growing as it goes; every part reads its clock from its length.
if [ -n "$src" ]; then ffmpeg -nostdin -v error -re -i "$src" -ac 1 -ar 16000 -flush_packets 1 -f s16le "$raw" &
else ffmpeg -nostdin -v error -f pulse -i "${MIC:-default}" -ac 1 -ar 16000 -flush_packets 1 -f s16le "$raw" &
fi
pids=($!)
trap 'kill ${pids[@]} 2>/dev/null; wait; ffmpeg -v error -y -f s16le -ar 16000 -ac 1 -i "$raw" "$out/audio.wav" && echo "kept in $out"' EXIT
trap 'exit 130' INT

"$HOME/.local/share/autopilot-whisper/bin/python" -I "$SPIKE/whisper-words.py" "$raw" --engine cpp --live > "$out/words" 2> "$out/whisper.log" &
pids+=($!)
mel=()
if [ -n "${REF[$song]}" ] && [ "$MELODY" != 0 ]; then
  python3 "$SPIKE/refalign.py" "${REF[$song]}" "${REF_TRUTH[$song]}" "$raw" --sections --song "$A/songs/$song.txt" --live --dump "$out/mel" &
  pids+=($!); mel=(--melody "$out/mel")
else
  echo "words only (no melody: MELODY=0 or no marked reference for $song)" >&2
fi
truth=()
[ -n "$src" ] && [ -f "${src%.*}-truth.txt" ] && truth=(--truth "${src%.*}-truth.txt")

echo "song $song, BELIEF=$BELIEF, ${src:-microphone ${MIC:-default}}; Ctrl C to stop"
"$SPIKE/target/release/autopilot-spike" --song "$A/songs/$song.txt" --live "$raw" --words "$out/words" --belief \
  "${mel[@]}" "${truth[@]}" --trace "$out/trace.jsonl" | tee "$out/follower.log"
tail -1 "$out/whisper.log"
