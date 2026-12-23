#!/usr/bin/env bash
# heavy COMMAND...  Runs one heavy command (build, tests, browser) in one of the shared slots, so that
# many agents never compile at once: each waits its turn and then goes at full speed. Who came first
# goes first; HEAVY_FIRST=1 goes before the others (orchestrator only).
S=$HOME/.cache/bidcad/slots; Q=$S/queue; mkdir -p "$Q"; N=${HEAVY_SLOTS:-3}; t0=$SECONDS
T=$( [ -n "${HEAVY_FIRST:-}" ] && printf 0 || printf 1 )$(date +%s%N).$$; : > "$Q/$T"
trap 'rm -f "$Q/$T"' EXIT; trap 'exit 130' INT TERM HUP
mine() { # is this the oldest ticket whose process still lives?
  local f p
  for f in "$Q"/*; do
    p=${f##*.}; [ "${f##*/}" = "$T" ] && return 0
    kill -0 "$p" 2>/dev/null && return 1; rm -f "$f"
  done; return 0
}
room() { # one slot more while the machine has room for it
  local load rest free; read -r load rest < /proc/loadavg; free=$(awk '/MemAvailable/ {print int($2/1048576)}' /proc/meminfo)
  [ "${load%.*}" -lt 14 ] && [ "$free" -ge 5 ]
}
while :; do
  if mine; then
    M=$N; room && M=$((N + 1))
    for i in $(seq 1 "$M"); do
      exec 9>"$S/$i.lock"
      if flock -n 9; then
        rm -f "$Q/$T"
        [ $((SECONDS - t0)) -gt 5 ] && echo "heavy: slot $i after $((SECONDS - t0)) s" >&2
        echo "$$ $(date +%H:%M:%S) $PWD $*" | cut -c1-300 > "$S/$i.who"
        export CARGO_BUILD_JOBS=3
        taskset -c 0-7 nice -n 19 ionice -c3 "$@" 9>&-; r=$?; : > "$S/$i.who"; exit $r
      fi
      exec 9>&-
    done
  fi
  sleep 1
done
