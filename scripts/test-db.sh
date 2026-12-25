#!/usr/bin/env bash
# A throwaway PostgreSQL 18 for tests: data in memory only, a free port on 127.0.0.1, at most 512 MB, gone at the end.
#
# Usage:
#   bash scripts/test-db.sh run COMMAND...    start it, run the command with BIDCAD_TEST_DATABASE_URL, remove it (also
#                                             after a failure or Ctrl-C); the exit code is the one of the command
#   bash scripts/test-db.sh up [NAME]         start one that stays, print the line to export; NAME tells several apart
#   bash scripts/test-db.sh down [NAME]       remove it
#   bash scripts/test-db.sh prepare           write the offline data of sqlx (crates/server-core/.sqlx) again
#
# The instance says of itself that it may be thrown away (bidcad.throwaway); tests refuse any other.
# The container carries com.bidcad.project=bidcad and ends by itself after two hours, whatever happened to this script.
# It is heavy work: scripts/heavy.sh bash scripts/test-db.sh run bash scripts/test-scope.sh rust bidcad-server-core
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
# postgres 18.7 (alpine), by tag and digest, the same as in docker/compose.yaml
IMAGE="postgres:18.7-alpine@sha256:8b91ad9fee480dd9c050dd82285299bd6922db2a7cf19afb00fdb936ec561ce5"
PREFIX="bidcad-test-db"
usage() { sed -n '2,14p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }
fail() { echo "test-db: $*" >&2; exit 1; }

container_of() {
  [[ "$1" =~ ^[A-Za-z0-9._-]+$ ]] || fail "not a name: $1"
  echo "$PREFIX-$1"
}

URL=""
start() { # start CONTAINER: sets URL
  local name="$1" password port i
  password="$(od -An -N16 -tx1 /dev/urandom | tr -d ' \n')"
  # The cluster lies in a tmpfs, which counts as memory of the container. Nothing here has to survive a power cut.
  docker run -d --rm --name "$name" \
    --label com.bidcad.project=bidcad --label com.bidcad.service=test-db \
    --memory 512m --memory-swap 512m --cpus 2 --cpu-shares 256 --pids-limit 200 \
    --security-opt no-new-privileges:true --read-only --tmpfs /tmp:size=16m --tmpfs /run/postgresql:size=1m \
    --tmpfs /var/lib/postgresql:size=360m \
    -p 127.0.0.1::5432 -e POSTGRES_PASSWORD="$password" \
    --entrypoint timeout "$IMAGE" -s INT 7200 docker-entrypoint.sh postgres \
    -c bidcad.throwaway=on -c shared_buffers=48MB -c work_mem=2MB -c maintenance_work_mem=16MB -c max_connections=60 -c max_parallel_workers=0 \
    -c wal_level=minimal -c max_wal_senders=0 -c min_wal_size=32MB -c max_wal_size=64MB \
    -c fsync=off -c synchronous_commit=off -c full_page_writes=off -c jit=off -c autovacuum_max_workers=1 >/dev/null \
    || fail "the container did not start"
  port="$(docker port "$name" 5432/tcp | head -1)"; port="${port##*:}"
  [[ "$port" =~ ^[0-9]+$ ]] || fail "no port"
  # Over TCP: the server that only prepares the cluster listens on the socket alone.
  for ((i = 0; i < 120; i++)); do
    if docker exec "$name" pg_isready -q -h 127.0.0.1 -U postgres 2>/dev/null; then
      URL="postgres://postgres:$password@127.0.0.1:$port/postgres"
      return 0
    fi
    docker inspect "$name" >/dev/null 2>&1 || fail "the database stopped while starting"
    sleep 0.5
  done
  docker logs --tail 20 "$name" >&2 || true
  fail "the database did not answer within a minute"
}
stop() { docker rm -f -v "$1" >/dev/null 2>&1 || true; }

CHILD=""
run_with_db() { # run_with_db COMMAND...
  local name rc=0
  name="$(container_of "run-$$")"
  # shellcheck disable=SC2064
  trap "stop '$name'" EXIT
  trap '[[ -n "$CHILD" ]] && kill -TERM "$CHILD" 2>/dev/null; wait; exit 130' INT TERM HUP
  start "$name"
  # In the background, so that a signal is answered at once and not when the command ends.
  BIDCAD_TEST_DATABASE_URL="$URL" BIDCAD_TEST_DATABASE_CONTAINER="$name" "$@" <&0 &
  CHILD=$!
  wait "$CHILD" || rc=$?
  return "$rc"
}

prepare() { # inside run_with_db: a database made of the files alone, then sqlx asks it about every query
  local core="$ROOT/crates/server-core" db=bidcad_prepare f
  psql_in() { docker exec -i "$BIDCAD_TEST_DATABASE_CONTAINER" psql -X -q -v ON_ERROR_STOP=1 -h /run/postgresql "$@"; }
  psql_in -U postgres -d postgres < "$core/setup/roles.sql"
  psql_in -U postgres -d postgres -c "create database $db owner postgres"
  psql_in -U postgres -d "$db" < "$core/setup/database.sql"
  for f in "$core"/migrations/[0-9]*.sql; do psql_in -1 -U bidcad_owner -d "$db" < "$f"; done
  rm -rf "$core/.sqlx"; mkdir -p "$core/.sqlx"
  touch "$core/src/lib.rs"
  DATABASE_URL="${BIDCAD_TEST_DATABASE_URL%/*}/$db" SQLX_OFFLINE=false SQLX_OFFLINE_DIR="$core/.sqlx" \
    cargo check --manifest-path "$ROOT/Cargo.toml" -p bidcad-server-core --all-targets
  touch "$core/src/lib.rs"
  echo "test-db: $(find "$core/.sqlx" -name 'query-*.json' | wc -l) queries written to crates/server-core/.sqlx"
}

case "${1:-}" in
  run) shift; [[ $# -gt 0 ]] || { usage >&2; exit 2; }; run_with_db "$@" ;;
  up)
    name="$(container_of "${2:-${BIDCAD_TASK:-dev}}")"
    docker inspect "$name" >/dev/null 2>&1 && fail "$name is there already"
    # shellcheck disable=SC2064
    trap "stop '$name'" EXIT; trap 'exit 130' INT TERM HUP
    start "$name"
    trap - EXIT
    echo "export BIDCAD_TEST_DATABASE_URL=$URL BIDCAD_TEST_DATABASE_CONTAINER=$name"
    ;;
  down) stop "$(container_of "${2:-${BIDCAD_TASK:-dev}}")" ;;
  prepare) run_with_db bash "${BASH_SOURCE[0]}" prepare-inside ;;
  prepare-inside) [[ -n "${BIDCAD_TEST_DATABASE_CONTAINER:-}" ]] || fail "only through prepare"; prepare ;;
  -h|--help) usage ;;
  *) usage >&2; exit 2 ;;
esac
