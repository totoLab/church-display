#!/usr/bin/env bash
# Per-section reference following (refalign.py --sections) on every marked test copy.
# Env P_END, P_ANY, HOLD tune it (defaults in refalign.py).
source "$(dirname "$0")/common.sh"
for t in "$A"/copies/*-truth.txt; do
  b=${t%-truth.txt}; n=$(basename "$b" | cut -d_ -f1)
  r=$(python3 -I "$SPIKE/refalign.py" "${REF[$n]}" "${REF_TRUTH[$n]}" "$(ls "$b".* | grep -v truth)" --truth "$t" --sections --song "$A/songs/$n.txt")
  printf "%-17s %-62s | %s\n" "$(basename "$b")" "$(grep matched <<<"$r" | sed 's/^ *//')" \
    "$(grep -E '^ +[0-9.]+s slide' <<<"$r" | awk '{printf "%s ", ($4=="missed"?"miss":$5)}')"
done
