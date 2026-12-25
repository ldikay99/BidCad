#!/bin/bash
# The steps of `cargo xtask wasm`, modules as arguments (render trace pdf engine), small ones optimised while the engine compiles.
cd "/media/dikay/Disco F/BidCad/.claude/worktrees/join"; source ~/.cargo/env; export PATH=$HOME/.local/bin:$PATH
export CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/join RUSTC_WRAPPER=sccache SCCACHE_DIR=$HOME/.cache/bidcad/sccache CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never BINARYEN_CORES=3
O=packages/engine-client/wasm; set -o pipefail
F="--enable-bulk-memory --enable-nontrapping-float-to-int --enable-sign-ext --enable-mutable-globals --enable-reference-types --enable-multivalue"
opt(){ wasm-opt -O3 $F $2 $O/$1_bg.wasm -o $O/$1_bg.opt.wasm && mv $O/$1_bg.opt.wasm $O/$1_bg.wasm && echo "$1 done $(date +%T) gzip $(gzip -9c $O/$1_bg.wasm | wc -c)" || echo "OPT FAILED $1"; }
for m in "$@"; do
  case $m in engine) p=bidcad-wasm; f=wasm-release; s=;; pdf) p=bidcad-wasm-pdf; f=wasm-pdf; s=--enable-simd;; *) p=bidcad-wasm-$m; f=wasm-render; s=--enable-simd;; esac
  n=${p//-/_}; echo "$m start $(date +%T)"
  ( [ -n "$s" ] && export CARGO_TARGET_WASM32_UNKNOWN_UNKNOWN_RUSTFLAGS="-C target-feature=+simd128"
    cargo build -q -p $p --lib --locked --target wasm32-unknown-unknown --profile $f ) || { echo "BUILD FAILED $m"; wait; exit 1; }
  wasm-bindgen --target web --out-dir $O --out-name $n $CARGO_TARGET_DIR/wasm32-unknown-unknown/$f/$n.wasm || { echo "BINDGEN FAILED $m"; wait; exit 1; }
  if [ $m = engine ]; then wait; opt $n "$s"; else opt $n "$s" & fi
done; wait
ls -la --time-style=+%H:%M $O/*bg.wasm; echo ALLDONE $(date +%T)
