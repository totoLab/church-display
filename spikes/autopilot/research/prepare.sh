#!/usr/bin/env bash
# Rebuild what the research scripts need from the raw recordings: slide files (songs/) and vocal buses (multitrack/).
# The 16 kHz WAVs in work/ are made on demand by the boards. Output holds lyrics: it stays in samples/ (gitignored).
set -e
source "$(dirname "$0")/common.sh"
song() { python3 -I "$SPIKE/vp-song.py" "$ROOT/samples/$1" "$2" > "$A/songs/$3.txt"; }
mkdir -p "$A/songs" "$A/work"
song "Grande è il Signore.json" 171 171; song "Grande è il Signore.json" 127 127; song "Grande è il Signore.json" 204 204
song "Grande è il Signore.json" 108 108; song "Grande è il Signore.json" 253 253
song "Inni di Lode.json" 371 371; song "Inni di Lode.json" 87 87
song Altri.json "non è Amor" se-cio; song rcyouth.json "Trono di lode" 127-rcy

# Vocal buses: the three singers' tracks mixed. Recording 4's tracks start up to 0.45 s apart (measured by
# cross-correlation of 10 ms envelopes, kb/autopilot-tests.md T10): the 2nd track (file-name order) delayed 0.45 s, the 3rd trimmed 0.44 s.
M=$A/multitrack
mix() { local t=("$1"/*.wav); ffmpeg -v error -y $2 -i "${t[0]}" $2 -i "${t[1]}" $2 -i "${t[2]}" -filter_complex "$3" "$4"; }  # the 3 singers' tracks
AMIX="amix=inputs=3:normalize=0:duration=longest,alimiter=limit=0.9"
[ -f "$M"/bus-371-credo-alle-promesse.wav ] || mix "$M/1-2-3" "-ss 588 -to 845" "$AMIX" "$M"/bus-371-credo-alle-promesse.wav
[ -f "$M"/bus-204-di-chi-temero.wav ] || mix "$M/1-2-3" "-ss 1015 -to 1212" "$AMIX" "$M"/bus-204-di-chi-temero.wav
[ -f "$M"/bus-87-ecco-sono-con-voi.wav ] || mix "$M/4" "" "[1]adelay=450[l];[2]atrim=start=0.44,asetpts=PTS-STARTPTS[s];[0][l][s]$AMIX" "$M"/bus-87-ecco-sono-con-voi.wav
echo "songs: $(ls "$A/songs" | tr '\n' ' ')"
