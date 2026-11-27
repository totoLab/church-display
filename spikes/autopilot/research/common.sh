# Shared paths for the autopilot research scripts (bash). Data lives in samples/autopilot/ (gitignored).
ROOT=$(cd "$(dirname "${BASH_SOURCE[0]}")/../../.." && pwd)
A=$ROOT/samples/autopilot
SPIKE=$ROOT/spikes/autopilot
VOSK_DIR=${VOSK_DIR:-$HOME/.local/share/vosk}
MODEL=${VOSK_MODEL:-$VOSK_DIR/vosk-model-small-it-0.22}
export LD_LIBRARY_PATH=$VOSK_DIR/vosk-linux-x86_64-0.3.45${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}

# Reference performance of each song (marked by the user): audio and truth file.
declare -A REF=(
  [171]="$(ls "$A"/room/*-171_*.mp3)"
  [127]="$(ls "$A"/room/*_merged_*-127_*.mp3)"
  [204]="$(ls "$A"/multitrack/bus-204-*.wav)"
  [371]="$(ls "$A"/multitrack/bus-371-*.wav)"
  [87]="$(ls "$A"/multitrack/bus-87-*.wav)"
)
declare -A REF_TRUTH=([171]=$A/room/171-truth.txt [127]=$A/room/127-truth.txt
  [204]=$A/multitrack/204-truth.txt [371]=$A/multitrack/371-truth.txt [87]=$A/multitrack/87-truth.txt)

# 16 kHz mono WAV of an audio file (what the Vosk spike reads), made in work/ when missing or stale.
wav16() {
  local out=$A/work/$(basename "${1%.*}").wav
  [ "$out" -nt "$1" ] || ffmpeg -v error -y -i "$1" -ac 1 -ar 16000 -sample_fmt s16 "$out"
  echo "$out"
}
