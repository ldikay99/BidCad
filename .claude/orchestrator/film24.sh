cd "/media/dikay/Disco F/BidCad/.claude/worktrees/join"; source ~/.cargo/env
export CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/join RUSTC_WRAPPER=sccache SCCACHE_DIR=$HOME/.cache/bidcad/sccache CARGO_INCREMENTAL=0 CARGO_TERM_COLOR=never
for i in 1 2 3; do echo "round $i $(date +%T) load $(cut -d' ' -f1 /proc/loadavg)"; timeout 400 cargo nextest run --locked --no-fail-fast --test-threads 2 -p bidcad-film 2>&1 | grep -aE "^ +(PASS|FAIL|TIMEOUT)|Summary" | cut -c1-120; done
