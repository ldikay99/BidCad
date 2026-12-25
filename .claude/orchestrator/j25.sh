cd "/media/dikay/Disco F/BidCad/.claude/worktrees/join"; source ~/.cargo/env
export CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/join RUSTC_WRAPPER=sccache SCCACHE_DIR=$HOME/.cache/bidcad/sccache CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
L=~/.cache/bidcad/work/orchestrator/j25.log
timeout 3000 cargo nextest run --locked --no-fail-fast --test-threads 3 -p bidcad-geom -p bidcad-io -p bidcad-doc -p bidcad-render -p bidcad-wasm -p bidcad-mcp -p bidcad-protocol -p bidcad-engine -E 'not package(bidcad-engine) or test(dim) or test(assoc) or test(grip) or test(stretch) or test(table) or test(attr) or test(block) or test(viewport) or test(layout) or test(prop) or test(registry_walk) or test(record) or test(dxf) or test(open)' > $L 2>&1; echo "tests $?"
grep -aE "Summary|^ +(FAIL|TIMEOUT)|^error" $L | sort -u | head -20
cargo clippy -q --locked -p bidcad-geom -p bidcad-io -p bidcad-render -p bidcad-engine -p bidcad-wasm --all-targets -- -D warnings 2>&1 | tail -5; cargo fmt --all -- --check | head -5
for x in layers branding "types --check"; do cargo xtask $x 2>&1 | tail -1 | cut -c1-200; done; date +%T
