#!/usr/bin/env bash
# heavy COMMAND...  Runs one heavy command (build, tests, browser) in one of the shared slots, so that
# many agents never compile at once: each waits its turn and then goes at full speed.
S=$HOME/.cache/bidcad/slots; mkdir -p "$S"; N=${HEAVY_SLOTS:-3}; t0=$SECONDS
while :; do
  for i in $(seq 1 "$N"); do
    exec 9>"$S/$i.lock"
    if flock -n 9; then
      [ $((SECONDS - t0)) -gt 5 ] && echo "heavy: slot $i after $((SECONDS - t0)) s" >&2
      echo "$$ $(date +%H:%M:%S) $PWD $*" | cut -c1-300 > "$S/$i.who"
      export CARGO_BUILD_JOBS=3
      taskset -c 0-7 nice -n 19 ionice -c3 "$@" 9>&-; r=$?; : > "$S/$i.who"; exit $r
    fi
    exec 9>&-
  done; sleep 2
done
