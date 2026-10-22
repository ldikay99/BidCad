#!/usr/bin/env bash
# BidCad resource hygiene (plan.md §9, REGLAS R-15). Every mode is idempotent and prints what it removed.
#
# Usage:
#   bash scripts/cleanup.sh --check              read-only leak report; exit 1 if something leaks
#   bash scripts/cleanup.sh --agent <task-id>    specialist at task end: kill own processes, delete work/target dirs, artifacts
#   bash scripts/cleanup.sh --gate               orchestrator after the gate: --agent gate + labelled docker + pnpm store prune
#   bash scripts/cleanup.sh --deep               orchestrator only, no agent running: --gate + stale caches, worktrees, images
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
CACHE="$HOME/.cache/bidcad"
LABEL="com.bidcad.project=bidcad"
usage() { sed -n '2,8p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }
say() { printf '%s\n' "$*"; }
have() { command -v "$1" >/dev/null 2>&1; }

# Processes that belong to BidCad work: command line mentions the repo, its worktrees or its cache dirs.
# Our own ancestor chain (the shell/gate that invoked us) and their direct children (the pipeline we run in)
# are never reported or killed.
own_pids() {
  local p=$$ anc=()
  while [[ -n "$p" && "$p" -gt 1 ]]; do anc+=("$p"); p="$(ps -o ppid= -p "$p" 2>/dev/null | tr -d ' ')"; done
  printf '%s\n' "${anc[@]}"
  ps -eo pid=,ppid= | awk -v list=" ${anc[*]} " 'index(list, " "$2" ") {print $1}'
}

bidcad_pids() {
  local pat="${1:-}" own
  own=" $(own_pids | tr '\n' ' ') "
  ps -eo pid=,args= | while read -r pid args; do
    [[ "$own" == *" $pid "* ]] && continue
    case "$args" in *cleanup.sh*|"ps -eo"*) continue ;; esac
    if [[ -n "$pat" ]]; then [[ "$args" == *"$pat"* ]] && echo "$pid"
    else [[ "$args" == *"$ROOT"* || "$args" == *"BidCad-wt"* || "$args" == *"$CACHE"* || "$args" == *bidcad-server* ]] && echo "$pid"; fi
  done
}

zombies() { ps -eo pid=,ppid=,stat=,comm= | awk '$3 ~ /^Z/'; }

report_resources() {
  say "== disk";   df -h "$ROOT" "$HOME" 2>/dev/null | sed 's/^/   /'
  say "== memory"; free -h | sed 's/^/   /'
  say "== cache dirs"
  if [[ -d "$CACHE" ]]; then du -sh "$CACHE"/targets/* "$CACHE"/work/* 2>/dev/null | sed 's/^/   /' || true; else say "   (none)"; fi
}

kill_list() { # kill_list <pid...> : TERM, wait, KILL
  local p; [[ $# -gt 0 ]] || return 0
  for p in "$@"; do
    if kill -TERM "$p" 2>/dev/null; then say "   TERM $p ($(ps -o args= -p "$p" 2>/dev/null | cut -c1-80))"; fi
  done
  sleep 2
  for p in "$@"; do
    if kill -0 "$p" 2>/dev/null && kill -KILL "$p" 2>/dev/null; then say "   KILL $p"; fi
  done
}

reap_zombies() { # signal parents of zombies we own (same user) so they reap them
  local z; z="$(zombies)"; [[ -z "$z" ]] && return 0
  say "== zombies"; say "$z" | sed 's/^/   /'
  awk '{print $2}' <<<"$z" | sort -u | while read -r ppid; do
    if [[ "$(ps -o user= -p "$ppid" 2>/dev/null)" == "$USER" ]] && kill -CHLD "$ppid" 2>/dev/null; then say "   SIGCHLD -> parent $ppid"; fi
  done
}

docker_labelled() { # docker_labelled <ps|volumes|networks|images>
  have docker || return 0
  case "$1" in
    ps) docker ps -a --filter "label=$LABEL" --format '{{.ID}} {{.Names}} {{.Status}}' ;;
    volumes) docker volume ls --filter "label=$LABEL" -q ;;
    networks) docker network ls --filter "label=$LABEL" -q ;;
    images) docker images --filter "label=$LABEL" -q ;;
  esac 2>/dev/null || true
}

mode_check() {
  local leaks=0 p
  say "BidCad cleanup --check — $(date '+%Y-%m-%d %H:%M %Z')"
  mapfile -t p < <(bidcad_pids "${1:-}")
  say "== processes (${#p[@]})"
  if [[ ${#p[@]} -gt 0 ]]; then ps -o pid=,etime=,rss=,args= -p "$(IFS=,; echo "${p[*]}")" | cut -c1-150 | sed 's/^/   /'; leaks=1; fi
  if [[ -n "$(zombies)" ]]; then say "== zombies"; zombies | sed 's/^/   /'; leaks=1; fi
  if [[ -n "$(docker_labelled ps)" ]]; then say "== labelled containers"; docker_labelled ps | sed 's/^/   /'; leaks=1; fi
  local tmp; tmp="$(find /tmp -maxdepth 1 -user "$USER" -name 'bidcad-*' 2>/dev/null || true)"
  if [[ -n "$tmp" ]]; then say "== /tmp/bidcad-*"; say "$tmp" | sed 's/^/   /'; leaks=1; fi
  local art; art="$(find "$ROOT" -maxdepth 3 \( -name test-results -o -name playwright-report -o -name '*.profraw' \) -not -path '*/node_modules/*' 2>/dev/null || true)"
  if [[ -n "$art" ]]; then say "== test artifacts"; say "$art" | sed 's/^/   /'; leaks=1; fi
  report_resources
  if [[ $leaks -eq 1 ]]; then say "RESULT: leaks found"; return 1; fi
  say "RESULT: clean"
}

mode_agent() {
  local id="${1:?task id required}" pids
  [[ "$id" =~ ^[A-Za-z0-9._-]+$ ]] || { say "invalid task id: $id"; exit 2; }
  say "BidCad cleanup --agent $id"
  local ledger="$CACHE/work/$id/pids"
  if [[ -f "$ledger" ]]; then
    say "== ledger processes"
    while read -r pid; do
      [[ -n "$pid" ]] || continue
      kill -0 "$pid" 2>/dev/null || continue
      kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null || true
      say "   TERM $pid"
    done < "$ledger"
  fi
  mapfile -t pids < <(bidcad_pids "targets/$id"; bidcad_pids "BidCad-wt/$id"; bidcad_pids "work/$id")
  [[ ${#pids[@]} -gt 0 ]] && { say "== task processes"; kill_list "${pids[@]}"; }
  reap_zombies
  if have docker && docker compose ls -q 2>/dev/null | grep -qx "bidcad-$id"; then
    say "== docker compose bidcad-$id"; docker compose -p "bidcad-$id" down -v --remove-orphans
  fi
  local d
  for d in "$CACHE/targets/$id" "$CACHE/work/$id"; do [[ -d "$d" ]] && { say "   rm -rf $d ($(du -sh "$d" | cut -f1))"; rm -rf "$d"; }; done
  for d in "$(dirname "$ROOT")/BidCad-wt/$id" "$ROOT"; do
    [[ -d "$d" ]] || continue
    find "$d" -maxdepth 3 \( -name test-results -o -name playwright-report \) -type d -not -path '*/node_modules/*' -prune -exec rm -rf {} + -print 2>/dev/null | sed 's/^/   rm /' || true
  done
  find /tmp -maxdepth 1 -user "$USER" -name "bidcad-$id*" -exec rm -rf {} + 2>/dev/null || true
  mode_check "$id" || true
}

mode_gate() {
  mode_agent gate
  if [[ -f "$CACHE/work/dev/pids" ]]; then
    say "== dev processes (scripts/dev.sh ledger)"
    bash "$ROOT/scripts/dev.sh" stop 2>&1 | sed 's/^/   /' || true
  fi
  say "== labelled docker resources"
  local ids=()
  mapfile -t ids < <(docker_labelled ps | awk '{print $1}')
  if [[ ${#ids[@]} -gt 0 ]]; then docker rm -f "${ids[@]}" >/dev/null && say "   removed containers: ${ids[*]}"; fi
  mapfile -t ids < <(docker_labelled volumes)
  if [[ ${#ids[@]} -gt 0 ]]; then docker volume rm "${ids[@]}" >/dev/null && say "   removed volumes: ${ids[*]}"; fi
  mapfile -t ids < <(docker_labelled networks)
  if [[ ${#ids[@]} -gt 0 ]]; then docker network rm "${ids[@]}" >/dev/null && say "   removed networks: ${ids[*]}"; fi
  if have pnpm && [[ -f "$ROOT/pnpm-workspace.yaml" ]]; then say "== pnpm store prune"; pnpm store prune 2>&1 | tail -1 | sed 's/^/   /'; fi
  reap_zombies
  report_resources
}

mode_deep() {
  mode_gate
  say "== deep"
  git -C "$ROOT" worktree prune -v 2>&1 | sed 's/^/   /' || true
  git -C "$ROOT" gc --auto --quiet 2>/dev/null || true
  if have docker; then docker image prune -af --filter "label=$LABEL" 2>/dev/null | tail -1 | sed 's/^/   /' || true; fi
  find "$CACHE/logs" -type f -mtime +14 -print -delete 2>/dev/null | sed 's/^/   rm /' || true
  find "$HOME/.cargo/registry/cache" -type f -name '*.crate' -atime +30 -print -delete 2>/dev/null | wc -l | xargs -I{} echo "   removed {} stale crate archives"
  # Targets of tasks whose worktree no longer exists
  if [[ -d "$CACHE/targets" ]]; then
    for t in "$CACHE"/targets/*; do
      [[ -d "$t" ]] || continue; id="$(basename "$t")"
      [[ "$id" == main || "$id" == gate ]] && continue
      [[ -d "$(dirname "$ROOT")/BidCad-wt/$id" ]] || { say "   rm -rf $t (orphan target)"; rm -rf "$t"; }
    done
  fi
  report_resources
}

case "${1:-}" in
  --check) mode_check "${2:-}" ;;
  --agent) mode_agent "${2:-}" ;;
  --gate)  mode_gate ;;
  --deep)  mode_deep ;;
  -h|--help|"") usage ;;
  *) say "unknown mode: $1"; usage; exit 2 ;;
esac
