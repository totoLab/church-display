#!/usr/bin/env bash
# Builds test audio for the spike from a song file: espeak-ng reads each slide in Italian,
# slides are joined with a short gap, and a "truth" file lists when each slide starts.
# Also writes a noisy copy (pink noise + a low drone, roughly "voice over music").
# Usage: ./make-test-audio.sh SONG.txt OUT_DIR [gap_seconds]
# Needs: espeak-ng, ffmpeg. Spoken, not sung: it tests the plumbing, not real singing.
set -euo pipefail
export LC_ALL=C   # an Italian LC_NUMERIC makes printf write "9,53", which bc can't read back
song=$1; out=$2; gap=${3:-0.4}
mkdir -p "$out"; rm -f "$out"/slide-*.wav "$out"/list.txt
ffmpeg -loglevel error -y -f lavfi -i anullsrc=r=16000:cl=mono -t "$gap" -sample_fmt s16 "$out/gap.wav"
n=0; t=0; : > "$out/truth.txt"
awk 'BEGIN{RS=""} {gsub(/(^|\n)#[^\n]*/,""); gsub(/^\n+/,""); if ($0!="") {gsub(/^R: */,""); print > sprintf("'"$out"'/slide-%02d.txt", ++i)}}' "$song"
for f in "$out"/slide-*.txt; do
  espeak-ng -v it -s 140 -w "$out/raw.wav" -f "$f"
  ffmpeg -loglevel error -y -i "$out/raw.wav" -ac 1 -ar 16000 -sample_fmt s16 "${f%.txt}.wav"
  echo "$t $n" >> "$out/truth.txt"
  d=$(ffprobe -v error -show_entries format=duration -of csv=p=0 "${f%.txt}.wav")
  t=$(echo "$t + $d + $gap" | bc -l | xargs printf '%.2f')
  echo "file '$(basename "${f%.txt}.wav")'" >> "$out/list.txt"; echo "file 'gap.wav'" >> "$out/list.txt"
  n=$((n+1))
done
(cd "$out" && ffmpeg -loglevel error -y -f concat -safe 0 -i list.txt -c copy clean.wav)
ffmpeg -loglevel error -y -i "$out/clean.wav" \
  -f lavfi -i "anoisesrc=r=16000:color=pink:amplitude=0.08" \
  -f lavfi -i "sine=f=110:r=16000,volume=0.15" \
  -filter_complex "[0][1][2]amix=inputs=3:duration=first:normalize=0" -ac 1 -sample_fmt s16 "$out/noisy.wav"
rm -f "$out/raw.wav"
echo "wrote $out/clean.wav, $out/noisy.wav, $out/truth.txt ($n slides)"
