#!/usr/bin/env bash
# How much room the recent steps of many people take in PostgreSQL, and how fast they are written, read and
# packed away (docs/architecture/storage-figures.md). Starts a PostgreSQL of its own in Docker with 1 GB of
# memory, fills the tables of ADR-0009 with steps of the sessions made by the example `history` of
# crates/wasm, measures, and removes the container again.
#
# Usage: bash scripts/history/database.sh results.ndjson [PEOPLE] [DRAWINGS each] [ROWS waiting in each]
# The defaults are 1000 30 100: a drawing has 0 to 199 steps that are not packed yet, 100 on average.
set -Eeuo pipefail
export LC_ALL=C
STEPS_FILE=${1:?results.ndjson of a session}
PEOPLE=${2:-1000} DRAWINGS=${3:-30} ROWS=${4:-100}
MARKS=${BIDCAD_HISTORY_MARKS:-10}
NAME=bidcad-history-$$
IMAGE=${BIDCAD_HISTORY_IMAGE:-postgres:18-alpine}
SECS=${BIDCAD_HISTORY_SECONDS:-30}

cleanup() { docker rm -fv "$NAME" >/dev/null 2>&1 || true; }
trap cleanup EXIT
trap 'exit 130' INT TERM

docker run -d --name "$NAME" --label com.bidcad.project=bidcad --network none --memory 1g --memory-swap 1g \
  --shm-size 256m --cpus 2 -e POSTGRES_PASSWORD=measure -e POSTGRES_DB=history "$IMAGE" \
  -c shared_buffers=256MB -c max_wal_size=2GB -c maintenance_work_mem=128MB >/dev/null
sql() { docker exec -i "$NAME" psql -h 127.0.0.1 -U postgres -d history -X -q -v ON_ERROR_STOP=1 "$@"; }
for _ in $(seq 60); do sql -c 'select 1' >/dev/null 2>&1 && break; sleep 1; done
step() { printf '\n== %s (load %s)\n' "$*" "$(cut -d' ' -f1 /proc/loadavg)"; }
sizes() {
  sql -c "select relname as table, n_live_tup as rows, pg_size_pretty(pg_table_size(relid)) as data,
    pg_size_pretty(pg_indexes_size(relid)) as indexes, pg_size_pretty(pg_total_relation_size(relid)) as total,
    round(pg_total_relation_size(relid)::numeric / greatest(n_live_tup, 1)) as bytes_a_row
    from pg_stat_user_tables where n_live_tup > 0 order by pg_total_relation_size(relid) desc"
}

step "tables"
sql <<'SQL'
create role app;
create table samples (n int generated always as identity (start 0 minvalue 0) primary key, body text not null);
create table drawings (tenant_id uuid not null, id uuid primary key, holder_id uuid not null, name text not null,
  head_seq bigint not null, created_at timestamptz not null default now());
create index on drawings (tenant_id);
-- as in the ADR: one row for every step
create table drawing_ops (tenant_id uuid not null, drawing_id uuid not null, seq bigint not null, step bigint not null,
  format smallint not null, before bigint not null, after bigint not null, command text not null, label text,
  author uuid not null, ai uuid, journal uuid not null, position int not null, body bytea not null,
  made_at timestamptz not null, primary key (drawing_id, seq), unique (journal, position));
-- the same with the body compressed by the browser before it is sent
create table ops_packed (like drawing_ops including all);
create table blobs (tenant_id uuid not null, id uuid primary key, drawing_id uuid not null, sha256 bytea not null, size bigint not null,
  unpacked_sha256 bytea not null, unpacked_size bigint not null, base_id uuid, place smallint not null, key text not null,
  created_at timestamptz not null default now(), unique (drawing_id, sha256));
create table drawing_versions (tenant_id uuid not null, id uuid primary key, drawing_id uuid not null, at_seq bigint not null,
  at_step bigint not null, kind smallint not null, rank smallint not null, blob_id uuid not null, drawing_digest bigint not null,
  checked_at timestamptz, author uuid not null, created_at timestamptz not null default now());
create index on drawing_versions (drawing_id, at_step);
SQL
for t in drawings drawing_ops ops_packed blobs drawing_versions; do
  sql -c "alter table $t enable row level security; grant select, insert, update, delete on $t to app;
    create policy own on $t to app using (tenant_id = current_setting('bidcad.tenant')::uuid)"
done
sql -c "grant select on samples to app; alter table samples add packed bytea"
# Steps of the session, each also compressed by itself as a browser does it.
node -e '
  const { gzipSync } = require("node:zlib");
  const lines = require("node:fs").readFileSync(process.argv[1], "utf8").trimEnd().split("\n").filter((l) => l.length < 262144);
  const every = Math.max(1, Math.floor(lines.length / 2000));
  for (let i = 0; i < lines.length; i += every)
    console.log(lines[i].replaceAll("\\", "\\\\") + "\t\\\\x" + gzipSync(lines[i]).toString("hex"));
' "$STEPS_FILE" | sql -c "copy samples (body, packed) from stdin"
K=$(sql -Atc 'select count(*) from samples')
sql -c "select count(*) as samples, round(avg(octet_length(body))) as bytes_a_step, round(avg(octet_length(packed))) as compressed from samples; analyze samples"
sql -c "insert into drawings (tenant_id, id, holder_id, name, head_seq)
  select md5('t' || p)::uuid, md5('d' || p || '-' || d)::uuid, md5('a' || p)::uuid, 'Drawing ' || d, $ROWS
  from generate_series(1, $PEOPLE) p, generate_series(1, $DRAWINGS) d; analyze drawings"

fill() { # TABLE SELECT: loads one table and says how long it took
  local t0=$SECONDS
  sql -c "insert into $1 $2" -c "vacuum (analyze) $1"
  echo "$1 filled in $((SECONDS - t0)) s"
}
row() { # BODY: the rows waiting in every drawing
  echo "select d.tenant_id, d.id, s, s, 1, hashint8extended(s, 1), hashint8extended(s, 2), 'command', null, d.holder_id, null,
    md5(d.id::text || s / 300)::uuid, s % 300, $1, now()
    from drawings d cross join generate_series(1, $ROWS) s join samples x on x.n = (s + abs(hashtext(d.id::text)) % 1000) % $K"
}
step "waiting steps: $((PEOPLE * DRAWINGS * ROWS)) rows; $MARKS versions of every drawing"
fill drawing_ops "$(row "convert_to(x.body, 'UTF8')")"
fill ops_packed "$(row x.packed)"
fill blobs "select tenant_id, gen_random_uuid(), id, sha256((id::text || s)::bytea), 40000, sha256((id::text || s || 'u')::bytea), 900000,
  gen_random_uuid(), 0, id::text || '/' || s, now() from drawings cross join generate_series(1, $MARKS) s"
fill drawing_versions "select tenant_id, gen_random_uuid(), id, s * 200, s * 200, 1, 1, gen_random_uuid(), s, now(), holder_id, now()
  from drawings cross join generate_series(1, $MARKS) s"
sizes

docker update --cpus 0.75 "$NAME" >/dev/null
PICK="\\set p random(1, $PEOPLE)
\\set d random(1, $DRAWINGS)
\\set k random(1, 1000000000)"
D="md5('d' || :p || '-' || :d)::uuid"
bench() { # NAME CLIENTS, the script on the standard input
  printf '%-44s' "$1"
  docker exec -i "$NAME" sh -c "cat > /tmp/b.sql; pgbench -h 127.0.0.1 -U postgres -n -c $2 -j 1 -T $SECS -f /tmp/b.sql history 2>&1" |
    awk '/latency average/ {l=$4} /^tps/ {t=$3} /failed transactions/ {f=$5} /ERROR/ {print} END {printf "%8.1f ms each, %7.0f a second, failed %s\n", l, t, f}'
}
step "reading, each time another drawing (0.75 processors)"
bench "all waiting steps of a drawing" 1 <<<"$PICK
select seq, body from drawing_ops where drawing_id = $D order by seq;"
bench "the same, compressed bodies" 1 <<<"$PICK
select seq, body from ops_packed where drawing_id = $D order by seq;"
bench "list of the versions of a drawing" 1 <<<"$PICK
select id, at_step, kind, rank, blob_id from drawing_versions where drawing_id = $D order by at_step;"
bench "size of what an account has waiting" 1 <<<"$PICK
select sum(octet_length(o.body)) from drawings d join drawing_ops o on o.drawing_id = d.id where d.tenant_id = md5('t' || :p)::uuid;"

echo "the last one, how the database does it:"
sql -At -c "explain (analyze, buffers, costs off) select sum(octet_length(o.body)) from drawings d join drawing_ops o on o.drawing_id = d.id
  where d.tenant_id = md5('t7')::uuid"

append() { # ROWS TABLE BODY
  cat <<SQL
$PICK
begin;
set local role app;
select set_config('bidcad.tenant', md5('t' || :p)::uuid::text, true);
update drawings set head_seq = head_seq + $1 where id = $D returning head_seq \\gset
insert into $2 select md5('t' || :p)::uuid, $D, :head_seq - s + 1, :head_seq - s + 1, 1, :k, :k, 'command', null, md5('a')::uuid, null,
  md5(:k::text || :p || :d)::uuid, s, $3, now() from generate_series(1, $1) s join samples x on x.n = (:k + s) % $K;
commit;
SQL
}
step "saving: one transaction a batch, each waits for the disk (8 at once)"
bench "1 step" 8 < <(append 1 drawing_ops "convert_to(x.body, 'UTF8')")
bench "1 step, compressed" 8 < <(append 1 ops_packed x.packed)
bench "20 steps" 8 < <(append 20 drawing_ops "convert_to(x.body, 'UTF8')")
bench "20 steps, compressed" 8 < <(append 20 ops_packed x.packed)

step "packing: the oldest rows of a drawing are read, then removed"
bench "one drawing" 1 <<<"$PICK
begin;
select count(body), max(length(body)) from drawing_ops where drawing_id = $D;
delete from drawing_ops where drawing_id = $D;
commit;"
t0=$SECONDS
sql -c "vacuum (analyze) drawing_ops"
echo "vacuum of the whole table afterwards: $((SECONDS - t0)) s"
sizes
docker stats --no-stream --format 'memory at the end: {{.MemUsage}}' "$NAME"
