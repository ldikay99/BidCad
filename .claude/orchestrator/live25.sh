O=~/.cache/bidcad/work/orchestrator; J="/media/dikay/Disco F/BidCad/.claude/worktrees/join"; cp -p $O/tools/ab.config.ts "$J/e2e/"
cd "$J/e2e"; AB_URL=http://127.0.0.1:47310 AB_OUT=$O/ab-live timeout 1200 pnpm exec playwright test -c ab.config.ts --workers 1 --project=chromium opens export plot panels split-view smoke 2>&1 | grep -E "✘|Error:|passed|failed|^ +[0-9]+\)" | cut -c1-200
rm -f "/media/dikay/Disco F/BidCad/.claude/worktrees/join/e2e/ab.config.ts"; date +%T
