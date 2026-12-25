#!/usr/bin/env bash
# BidCad local development orchestration (REGLAS R-22, R-23; D-07, D-08): Docker for services only, apps run natively.
#
# Usage: bash scripts/dev.sh <command> [options]
#   ports                      check every BidCad port (web 47310, preview 47311, api 47320, pg 47332, smtp 47325,
#                              mail-ui 47326): free, or held by BidCad itself. Prints the owner of a busy port; exit 1 on conflict
#   services up                start PostgreSQL + Mailpit (docker compose project "bidcad") and wait until healthy
#   services down              stop and remove the service containers and network (the database volume is kept)
#   services status            show the state of the service containers
#   services logs [--follow] [service]   print the last 200 log lines (optionally follow)
#   services reset --yes       down -v (DELETES the database volume), then up
#   server                     run `cargo run -p bidcad-server` in the foreground on 127.0.0.1:$BIDCAD_API_PORT (if apps/server exists)
#   web                        run `pnpm --filter web dev` in the foreground on 127.0.0.1:$BIDCAD_WEB_PORT (if apps/web exists)
#   all                        ports -> services up -> server and web in the background (pid ledger + logs, see below)
#   stop [--with-services]     stop what `all` started (process groups from the ledger), verify the ports are free;
#                              with --with-services also run `services down`
#   -h, --help                 this help
# Files: .env is created from .env.example when missing. Pid ledger: $HOME/.cache/bidcad/work/dev/pids.
#        Logs: $HOME/.cache/bidcad/logs/dev-server.log and dev-web.log. Cargo output: $HOME/.cache/bidcad/targets/dev
#        (never the NTFS repo disk). Invoke as `bash scripts/dev.sh ...`; no exec bit is required.
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SELF="$ROOT/scripts/dev.sh"
CACHE="$HOME/.cache/bidcad"
WORK="$CACHE/work/dev"
LEDGER="$WORK/pids"
LOGS="$CACHE/logs"
LABEL_KEY="com.bidcad.project"
LABEL_VAL="bidcad"

usage() { sed -n '2,20p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }
say() { printf '%s\n' "$*"; }
err() { printf 'dev.sh: %s\n' "$*" >&2; }
have() { command -v "$1" >/dev/null 2>&1; }

cd "$ROOT"

# ---------------------------------------------------------------------------------------------------------------------
# Environment
# ---------------------------------------------------------------------------------------------------------------------

ensure_env() {
  if [[ ! -f "$ROOT/.env" ]]; then
    [[ -f "$ROOT/.env.example" ]] || { err ".env.example not found in $ROOT"; exit 2; }
    local drawn; drawn="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
    sed -e "s/^POSTGRES_PASSWORD=$/POSTGRES_PASSWORD=$drawn/" -e "s#^\(DATABASE_URL=postgres://[^:]*:\)@#\1$drawn@#" "$ROOT/.env.example" > "$ROOT/.env"
    say "created .env from .env.example, with a database password of its own"
  fi
}

# Export KEY=VALUE lines of .env without executing them. A literal $HOME is expanded; values already present in the
# environment win. Quotes around a value are stripped.
load_env() {
  local line key val
  ensure_env
  while IFS= read -r line || [[ -n "$line" ]]; do
    [[ "$line" =~ ^[[:space:]]*([A-Za-z_][A-Za-z0-9_]*)=(.*)$ ]] || continue
    key="${BASH_REMATCH[1]}"; val="${BASH_REMATCH[2]}"
    val="${val%%[[:space:]]#*}"                      # trailing inline comment
    val="${val%"${val##*[![:space:]]}"}"             # trailing whitespace
    if [[ "$val" =~ ^\"(.*)\"$ || "$val" =~ ^\'(.*)\'$ ]]; then val="${BASH_REMATCH[1]}"; fi
    val="${val//\$\{HOME\}/$HOME}"; val="${val//\$HOME/$HOME}"
    [[ -n "${!key+x}" ]] || export "$key=$val"
  done < "$ROOT/.env"
  : "${BIDCAD_WEB_PORT:=47310}" "${BIDCAD_PREVIEW_PORT:=47311}" "${BIDCAD_API_PORT:=47320}"
  : "${BIDCAD_PG_PORT:=47332}" "${BIDCAD_SMTP_PORT:=47325}" "${BIDCAD_MAIL_UI_PORT:=47326}"
}

# ---------------------------------------------------------------------------------------------------------------------
# Ports
# ---------------------------------------------------------------------------------------------------------------------

port_value() { # port_value <name>
  case "$1" in
    web) echo "$BIDCAD_WEB_PORT" ;;
    preview) echo "$BIDCAD_PREVIEW_PORT" ;;
    api) echo "$BIDCAD_API_PORT" ;;
    pg) echo "$BIDCAD_PG_PORT" ;;
    smtp) echo "$BIDCAD_SMTP_PORT" ;;
    mail-ui) echo "$BIDCAD_MAIL_UI_PORT" ;;
    *) err "unknown port name: $1"; return 2 ;;
  esac
}

port_label() {
  case "$1" in
    web) echo "web dev server" ;;
    preview) echo "web preview / E2E" ;;
    api) echo "API server" ;;
    pg) echo "PostgreSQL" ;;
    smtp) echo "dev SMTP (Mailpit)" ;;
    mail-ui) echo "dev mail UI (Mailpit)" ;;
    *) echo "$1" ;;
  esac
}

pid_is_ours() { # a process is ours when its session leader is listed in the pid ledger
  local sid
  [[ -f "$LEDGER" ]] || return 1
  sid="$(ps -o sid= -p "$1" 2>/dev/null | tr -d ' ')"
  [[ -n "$sid" ]] && grep -qx "$sid" "$LEDGER"
}

# Sets PORT_STATE (free|bidcad|other) and PORT_OWNER (description) for a TCP port.
port_state() {
  local port="$1" row name cn lbl pid pidn
  PORT_STATE=free; PORT_OWNER=""
  if have docker; then
    row="$(docker ps --filter "publish=$port" --format '{{.Names}}|{{.Label "'"$LABEL_KEY"'"}}' 2>/dev/null | head -1 || true)"
    if [[ -n "$row" ]]; then
      cn="${row%%|*}"; lbl="${row#*|}"
      PORT_OWNER="docker container $cn"
      if [[ "$lbl" == "$LABEL_VAL" ]]; then PORT_STATE=bidcad; else PORT_STATE=other; PORT_OWNER+=" (not a BidCad container)"; fi
      return 0
    fi
  fi
  have ss || { err "ss (iproute2) is required to inspect ports"; exit 2; }
  row="$(ss -H -ltnp "sport = :$port" 2>/dev/null | head -1 || true)"
  [[ -n "$row" ]] || return 0
  pid="$(grep -o 'pid=[0-9]*' <<<"$row" | head -1 || true)"; pidn="${pid#pid=}"
  if [[ -n "$pidn" ]]; then
    name="$(ps -o comm= -p "$pidn" 2>/dev/null || true)"
    PORT_OWNER="pid $pidn ($name): $(ps -o args= -p "$pidn" 2>/dev/null | cut -c1-90)"
    if pid_is_ours "$pidn"; then PORT_STATE=bidcad; else PORT_STATE=other; fi
  else
    PORT_OWNER="unknown owner (another user or container proxy)"; PORT_STATE=other
  fi
}

# check_ports <name...> : print a table, return 1 when any port is busy and not held by BidCad.
check_ports() {
  local name port rc=0
  for name in "$@"; do
    port="$(port_value "$name")"
    port_state "$port"
    case "$PORT_STATE" in
      free)   printf '  %-6s %-24s %-8s free\n' "$port" "$(port_label "$name")" "$name" ;;
      bidcad) printf '  %-6s %-24s %-8s held by BidCad: %s\n' "$port" "$(port_label "$name")" "$name" "$PORT_OWNER" ;;
      other)  printf '  %-6s %-24s %-8s CONFLICT: %s\n' "$port" "$(port_label "$name")" "$name" "$PORT_OWNER"; rc=1 ;;
    esac
  done
  return "$rc"
}

cmd_ports() {
  load_env
  say "BidCad ports (127.0.0.1):"
  if check_ports web preview api pg smtp mail-ui; then say "RESULT: no conflicts"; else say "RESULT: port conflict (see above)"; return 1; fi
}

# ---------------------------------------------------------------------------------------------------------------------
# Docker services
# ---------------------------------------------------------------------------------------------------------------------

compose() { docker compose -p bidcad -f docker/compose.yaml --env-file .env "$@"; }

require_docker() { have docker || { err "docker is not installed"; exit 2; }; docker info >/dev/null 2>&1 || { err "docker daemon is not reachable"; exit 2; }; }

services_up() {
  say "== services up"
  check_ports pg smtp mail-ui || { err "free the conflicting ports above (or change them in .env) and retry"; return 1; }
  compose up -d --wait --wait-timeout 120
  compose ps
  say "PostgreSQL: postgres://${POSTGRES_USER:-bidcad}:***@127.0.0.1:$BIDCAD_PG_PORT/${POSTGRES_DB:-bidcad}"
  say "Mailpit:    SMTP 127.0.0.1:$BIDCAD_SMTP_PORT, UI http://127.0.0.1:$BIDCAD_MAIL_UI_PORT"
}

services_down() { say "== services down (database volume bidcad-pgdata is kept)"; compose down --remove-orphans; }

cmd_services() {
  local sub="${1:-}"; shift || true
  load_env; require_docker
  case "$sub" in
    up) services_up ;;
    down) services_down ;;
    status) compose ps -a ;;
    logs)
      local follow=() svc=()
      while [[ $# -gt 0 ]]; do
        case "$1" in -f|--follow) follow=(-f) ;; postgres|mailpit) svc+=("$1") ;; *) err "services logs: unknown argument $1"; exit 2 ;; esac
        shift
      done
      compose logs --tail 200 "${follow[@]}" "${svc[@]}"
      ;;
    reset)
      if [[ "${1:-}" != "--yes" ]]; then err "services reset deletes the database volume bidcad-pgdata; re-run with --yes to confirm"; exit 2; fi
      say "== services reset"
      compose down -v --remove-orphans
      services_up
      ;;
    *) err "usage: services up|down|status|logs [--follow] [service]|reset --yes"; exit 2 ;;
  esac
}

# ---------------------------------------------------------------------------------------------------------------------
# Native apps
# ---------------------------------------------------------------------------------------------------------------------

has_server() { [[ -f "$ROOT/apps/server/Cargo.toml" ]]; }
has_web() { [[ -f "$ROOT/apps/web/package.json" ]]; }

require_free_or_ours() { # require_free_or_ours <port-name>
  local port; port="$(port_value "$1")"; port_state "$port"
  if [[ "$PORT_STATE" == other ]]; then err "port $port ($1) is busy: $PORT_OWNER"; exit 1; fi
}

cmd_server() {
  load_env
  if ! has_server; then say "server: apps/server not present yet"; return 0; fi
  require_free_or_ours api
  if [[ -f "$HOME/.cargo/env" ]]; then
    set +u
    # shellcheck source=/dev/null
    source "$HOME/.cargo/env"
    set -u
  fi
  export PATH="$HOME/.local/bin:$PATH"
  export CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-$CACHE/targets/dev}"
  export CARGO_BUILD_JOBS="${CARGO_BUILD_JOBS:-4}"
  export BIDCAD_API_HOST=127.0.0.1
  export BIDCAD_BIND_ADDR="127.0.0.1:$BIDCAD_API_PORT"
  mkdir -p "${BIDCAD_STORAGE_DIR:-$HOME/.local/share/bidcad/storage}" "$CARGO_TARGET_DIR"
  say "server: cargo run -p bidcad-server on $BIDCAD_BIND_ADDR (target dir $CARGO_TARGET_DIR)"
  exec cargo run -p bidcad-server
}

cmd_web() {
  load_env
  if ! has_web; then say "web: apps/web not present yet"; return 0; fi
  require_free_or_ours web
  export BIDCAD_WEB_HOST=127.0.0.1
  say "web: pnpm --filter web dev on 127.0.0.1:$BIDCAD_WEB_PORT"
  exec pnpm --filter web dev --host 127.0.0.1 --port "$BIDCAD_WEB_PORT" --strictPort
}

# spawn <name> <subcommand>: start `dev.sh <subcommand>` as its own session; the wrapper records its pid in the ledger
# (the exec chain keeps that pid for the real process, so the pid is also the process group id).
spawn() {
  local name="$1" sub="$2" log="$LOGS/dev-$1.log"
  : > "$log"
  # shellcheck disable=SC2016
  setsid bash -c 'echo "$$" >> "$1"; shift; exec bash "$@"' _ "$LEDGER" "$SELF" "$sub" >> "$log" 2>&1 < /dev/null &
  disown
  say "   $name: started ($sub), log $log"
}

ledger_live() { # live session-leader pids from the ledger
  local pid sid
  [[ -f "$LEDGER" ]] || return 0
  while read -r pid; do
    [[ "$pid" =~ ^[0-9]+$ ]] || continue
    kill -0 "$pid" 2>/dev/null || continue
    sid="$(ps -o sid= -p "$pid" 2>/dev/null | tr -d ' ')"
    [[ "$sid" == "$pid" ]] && echo "$pid"
  done < "$LEDGER"
}

cmd_all() {
  load_env
  say "== ports"
  check_ports web preview api pg smtp mail-ui || { err "port conflict; nothing started"; return 1; }
  if [[ -n "$(ledger_live)" ]]; then err "dev processes are already running (pids: $(ledger_live | tr '\n' ' ')); run 'bash scripts/dev.sh stop' first"; return 1; fi
  require_docker
  services_up
  say "== apps"
  mkdir -p "$WORK" "$LOGS"; : > "$LEDGER"
  local expected=0
  if has_server; then spawn server server; expected=$((expected + 1)); else say "   server: apps/server not present yet"; fi
  if has_web; then spawn web web; expected=$((expected + 1)); else say "   web: apps/web not present yet"; fi
  [[ $expected -gt 0 ]] || { say "nothing to run in the background yet; services are up"; return 0; }

  for _ in 1 2 3 4 5 6 7 8 9 10; do
    if [[ "$(wc -l < "$LEDGER")" -ge "$expected" ]]; then break; fi
    sleep 0.5
  done
  sleep 2
  local live; live="$(ledger_live | wc -l)"
  if [[ "$live" -lt "$expected" ]]; then
    err "a background process exited early; recent log output:"
    tail -n 15 "$LOGS"/dev-*.log >&2 || true
    return 1
  fi
  say "running: pids $(ledger_live | tr '\n' ' ')(ledger $LEDGER); stop with: bash scripts/dev.sh stop"
  say "web http://127.0.0.1:$BIDCAD_WEB_PORT  api http://127.0.0.1:$BIDCAD_API_PORT  mail http://127.0.0.1:$BIDCAD_MAIL_UI_PORT"
}

cmd_stop() {
  local with_services=0
  [[ "${1:-}" == "--with-services" ]] && with_services=1
  load_env
  say "== stop"
  local pids=() pid
  mapfile -t pids < <(ledger_live)
  if [[ ${#pids[@]} -eq 0 ]]; then say "   no live dev processes in the ledger"; fi
  for pid in "${pids[@]}"; do
    if kill -TERM -- "-$pid" 2>/dev/null; then say "   TERM process group $pid"; fi
  done
  for _ in {1..20}; do
    local alive=0
    for pid in "${pids[@]}"; do pgrep -s "$pid" >/dev/null 2>&1 && alive=1; done
    [[ $alive -eq 0 ]] && break
    sleep 0.5
  done
  for pid in "${pids[@]}"; do
    if pgrep -s "$pid" >/dev/null 2>&1 && kill -KILL -- "-$pid" 2>/dev/null; then say "   KILL process group $pid"; fi
  done
  rm -f "$LEDGER"
  if [[ $with_services -eq 1 ]]; then require_docker; services_down; fi
  say "== verify ports"
  local rc=0 name port
  for name in web preview api; do
    port="$(port_value "$name")"; port_state "$port"
    case "$PORT_STATE" in
      free) printf '  %-6s %-8s free\n' "$port" "$name" ;;
      bidcad) printf '  %-6s %-8s STILL HELD by BidCad: %s\n' "$port" "$name" "$PORT_OWNER"; rc=1 ;;
      other) printf '  %-6s %-8s busy (not started by dev.sh, left alone): %s\n' "$port" "$name" "$PORT_OWNER" ;;
    esac
  done
  if [[ $rc -eq 0 ]]; then say "RESULT: stopped"; else say "RESULT: some BidCad-owned ports are still held"; fi
  return "$rc"
}

# ---------------------------------------------------------------------------------------------------------------------

cmd="${1:-}"; shift || true
case "$cmd" in
  ports) cmd_ports ;;
  services) cmd_services "$@" ;;
  server) cmd_server ;;
  web) cmd_web ;;
  all) cmd_all ;;
  stop) cmd_stop "$@" ;;
  -h|--help|help|"") usage ;;
  *) err "unknown command: $cmd"; usage; exit 2 ;;
esac
