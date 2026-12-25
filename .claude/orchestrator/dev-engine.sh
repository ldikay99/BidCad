# the four engine-client test files that need the engine with test hooks, in the join worktree
cd "/media/dikay/Disco F/BidCad/.claude/worktrees/join"; . ~/.cargo/env
export CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/join RUSTC_WRAPPER=sccache SCCACHE_DIR=$HOME/.cache/bidcad/sccache CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
K=$HOME/.cache/bidcad/work/orchestrator/wasm-keep; O=$HOME/.cache/bidcad/work/orchestrator/dev-engine
mkdir -p $K; cp -p packages/engine-client/wasm/* $K/
date +%T; cargo xtask wasm --dev > $O-build.log 2>&1; r=$?; echo "build $r $(date +%T)"; [ $r = 0 ] || { cp -p $K/* packages/engine-client/wasm/; exit 1; }
cd packages/engine-client; pnpm exec vitest run --maxWorkers 1 test/engine.browser.test.ts test/fonts-vfs.browser.test.ts test/split.browser.test.ts test/view3d.browser.test.ts > $O-test.log 2>&1; echo "tests $? $(date +%T)"
grep -aE "FAIL|Tests |Test Files " $O-test.log | sort -u | cut -c1-190
cd ../..; cp -p $K/* packages/engine-client/wasm/ && rm -r "$K"; echo restored
