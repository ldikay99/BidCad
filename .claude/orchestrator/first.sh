O=~/.cache/bidcad/work/orchestrator; J="/media/dikay/Disco F/BidCad/.claude/worktrees/join"; cd "$J/apps/web"
node node_modules/vite/bin/vite.js preview --port 47333 --strictPort --host 127.0.0.1 > $O/prev-first.log 2>&1 & S=$!; trap 'kill $S 2>/dev/null' EXIT
for i in $(seq 60); do curl -s -o /dev/null http://127.0.0.1:47333/ && break; sleep 0.5; done
for h in gl vulkan; do echo "== $h"; node $O/tools/first.mjs http://127.0.0.1:47333/ 8 $h; done; date +%T
