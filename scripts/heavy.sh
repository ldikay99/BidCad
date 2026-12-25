#!/usr/bin/env bash
# heavy COMMAND...  Runs one heavy command (build, tests, browser) in one of the shared slots, so that
# many agents never compile at once: each waits its turn and then goes at full speed. Who came first
# goes first; HEAVY_FIRST=1 goes before the others (orchestrator only). HEAVY_LIGHT=1 is a lane of its
# own for one short command (a check of one crate, one test file): one at a time, on three cores, stopped
# after 150 s. Helper crates outside the repository get its compiler too, so that the shared cache serves them.
# HEAVY_MOST is the longest one command may hold a turn, in seconds (5400): what hangs must not stop the others.
# Every command runs in a box of the system (slice app-bidcad): the owner's programs go before it on all cores,
# `nice` alone counts only between programs of one window; and what a command leaves behind (a browser, a server)
# is closed with the box. It waits for a command in the background, so that stopping `heavy` stops the command too.
BOX=bidcad-$$
box() {
  local user="systemctl --user"
  if $user set-property --runtime app-bidcad.slice CPUWeight=idle MemoryHigh=8G 2>/dev/null; then
    systemd-run --user --scope -q --slice=app-bidcad.slice --unit="$BOX" -p TimeoutStopSec=5 -- "$@"
  else "$@"; fi
}
unbox() { systemctl --user stop "$BOX.scope" 2>/dev/null; }
S=$HOME/.cache/bidcad/slots; Q=$S/queue; mkdir -p "$Q"; N=${HEAVY_SLOTS:-3}; t0=$SECONDS
[ -n "${RUSTUP_TOOLCHAIN:-}" ] || export RUSTUP_TOOLCHAIN=1.99.1
ulimit -e 1 2>/dev/null # test browsers would raise their own priority above the owner's programs
if [ -n "${HEAVY_LIGHT:-}" ]; then
  exec 8>"$S/light.lock"; flock 8
  export CARGO_BUILD_JOBS=2; unset HEAVY_LIGHT
  trap unbox EXIT; trap 'exit 130' INT TERM HUP
  box taskset -c 5-7 nice -n 19 ionice -c3 timeout 150 "$@" 8>&- <&0 & wait $!; r=$?
  [ "$r" -eq 124 ] && echo "heavy: not a short command, stopped after 150 s: take a normal turn" >&2
  exit "$r"
fi
T=$( [ -n "${HEAVY_FIRST:-}" ] && printf 0 || printf 1 )$(date +%s%N).$$; : > "$Q/$T"
trap 'rm -f "$Q/$T"; unbox' EXIT; trap 'exit 130' INT TERM HUP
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
tight() { # under 4 GB free and others at work: no new turn, or the system closes programs of the owner
  local i; [ "$(awk '/MemAvailable/ {print int($2/1048576)}' /proc/meminfo)" -ge 4 ] && return 1
  for i in $(seq 1 $((N + 1))); do flock -n "$S/$i.lock" true || return 0; done; return 1
}
while :; do
  if mine && ! tight; then
    M=$N; room && M=$((N + 1))
    for i in $(seq 1 "$M"); do
      exec 9>"$S/$i.lock"
      if flock -n 9; then
        rm -f "$Q/$T"
        [ $((SECONDS - t0)) -gt 5 ] && echo "heavy: slot $i after $((SECONDS - t0)) s" >&2
        echo "$$ $(date +%H:%M:%S) $PWD $*" | cut -c1-300 > "$S/$i.who"
        export CARGO_BUILD_JOBS=3
        box taskset -c 0-7 nice -n 19 ionice -c3 timeout -k 20 "${HEAVY_MOST:-5400}" "$@" 9>&- <&0 & wait $!; r=$?; [ "$r" -eq 124 ] && echo "heavy: stopped after ${HEAVY_MOST:-5400} s: something hangs, or it is work for several turns" >&2; : > "$S/$i.who"; exit $r
      fi
      exec 9>&-
    done
  fi
  sleep 1
done
