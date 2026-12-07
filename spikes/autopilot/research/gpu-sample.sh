#!/usr/bin/env bash
# Sample the AMD GPU (sysfs) every 0.5 s while a command runs, then print average / peak.
# usage: gpu-sample.sh COMMAND [ARGS...]     (the command's stdout/stderr pass through)
D=$(ls -d /sys/class/drm/card*/device | while read d; do [ -e $d/gpu_busy_percent ] && echo $d && break; done)
P=$(ls $D/hwmon/hwmon*/power1_average 2>/dev/null | head -1)
L=$(mktemp)
( while :; do echo "$(cat $D/gpu_busy_percent) $(( $(cat $D/mem_info_vram_used) / 1048576 )) $([ -n "$P" ] && echo $(( $(cat $P) / 1000000 )) || echo 0)" >> $L; sleep 0.5; done ) &
S=$!
"$@"; RC=$?
kill $S 2>/dev/null; wait $S 2>/dev/null
awk -v tot=$(( $(cat $D/mem_info_vram_total) / 1048576 )) '{b+=$1; if($1>bm)bm=$1; if($2>vm)vm=$2; if($3>pm)pm=$3; p+=$3; if($1>5)a++; n++}
  END{printf "gpu: %d samples, busy avg %.0f%% (>5%% in %.0f%% of samples), peak %d%%; VRAM peak %d of %d MB; power avg %.0f W, peak %d W\n", n, b/n, 100*a/n, bm, vm, tot, p/n, pm}' $L >&2
rm -f $L; exit $RC
