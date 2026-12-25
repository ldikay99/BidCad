#!/usr/bin/env bash
# Repeats every measurement of docs/architecture/storage-figures.md.
#
#   bash scripts/history/run.sh OUT [sessions] [figures] [browser] [database]
#
# With no part named all four run, one after the other. OUT keeps the sessions (some GB with huge drawings) and
# the results. Drawings to edit are read, never changed:
#   BIDCAD_HISTORY_SMALL, BIDCAD_HISTORY_HUGE   DXF files; without them those sessions are left out
#   BIDCAD_HISTORY_WASM                          folder of bidcad_wasm.js (default packages/engine-client/wasm)
#   BIDCAD_HISTORY_AS                            ending of the version files (default dxf): for a format of our own
#   BIDCAD_HISTORY_LEVEL                         zstd level (default 9)
#   BIDCAD_HISTORY_PEOPLE                        in the database (default 1000, 100 rows in each of 30 drawings)
# "browser" uses the graphics card and needs `pnpm install`, wasm-bindgen, wasm-opt and clang; "database" Docker.
set -Eeuo pipefail
cd "$(dirname "$0")/../.."
OUT=$(realpath -m "${1:?folder for the results}")
shift
PARTS=" ${*:-sessions figures browser database} "
TARGET=${CARGO_TARGET_DIR:-$PWD/target}
LEVEL=${BIDCAD_HISTORY_LEVEL:-9}
S=$OUT/sessions
mkdir -p "$S"
part() { [[ $PARTS == *" $1 "* ]] && printf '\n== %s (load %s)\n' "$1" "$(cut -d' ' -f1 /proc/loadavg)"; }

if part sessions; then
  cargo build --release -p bidcad-wasm --example history
  make() { "$TARGET/release/examples/history" make "$@"; }
  make hand "$S/hand" --steps 4000 --every 200
  make ai-few "$S/ai-few" --steps 400 --every 200
  make ai-many "$S/ai-many" --steps 10000 --every 200
  if [ -n "${BIDCAD_HISTORY_SMALL:-}" ]; then
    make edits "$S/edits" --base "$BIDCAD_HISTORY_SMALL" --steps 20000 --every 200
    make moves "$S/moves" --base "$BIDCAD_HISTORY_SMALL" --steps 1000 --every 200
  fi
  [ -z "${BIDCAD_HISTORY_HUGE:-}" ] || make edits "$S/huge" --base "$BIDCAD_HISTORY_HUGE" --steps 1000 --every 200
fi
if part figures; then
  node scripts/history/figures.mjs "$S"/*/ --level "$LEVEL" --as "${BIDCAD_HISTORY_AS:-dxf}" --out "$OUT/figures.json" | tee "$OUT/figures.md"
fi
if part browser; then
  P=$OUT/packer
  CARGO_TARGET_DIR=$TARGET cargo build --release --target wasm32-unknown-unknown --manifest-path scripts/history/packer/Cargo.toml
  wasm-bindgen --target web --out-dir "$P" "$TARGET/wasm32-unknown-unknown/release/packer.wasm"
  wasm-opt -Os --enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals \
    --enable-multivalue --enable-reference-types "$P/packer_bg.wasm" -o "$P/small.wasm"
  mv "$P/small.wasm" "$P/packer_bg.wasm"
  echo "packing library: $(stat -c %s "$P/packer_bg.wasm") bytes, $(gzip -9c "$P/packer_bg.wasm" | wc -c) compressed"
  # The last state with nothing and with 199 steps after its version, 500 steps back, and the oldest one.
  cases=("$S/hand:4000:4000" "$S/hand:3800:3999" "$S/hand:3400:3500" "$S/hand:200:200")
  [ ! -d "$S/huge" ] || cases+=("$S/huge:1000:1000" "$S/huge:800:999" "$S/huge:400:500" "$S/huge:0:0")
  node scripts/history/browser.mjs "${BIDCAD_HISTORY_WASM:-packages/engine-client/wasm}" "${cases[@]}" \
    --packer "$P" --level "$LEVEL" --out "$OUT/browser.json"
fi
if part database; then
  bash scripts/history/database.sh "$S/hand/results.ndjson" "${BIDCAD_HISTORY_PEOPLE:-1000}" | tee "$OUT/database.txt"
fi
