#!/bin/bash
# part.sh NAME PORT SPECS... : one part of the browser tests against the built app, own preview server
J="/media/dikay/Disco F/BidCad/.claude/worktrees/join"; O=~/.cache/bidcad/work/orchestrator; n=$1; P=$2; shift 2
cd "$J/apps/web"; node node_modules/vite/bin/vite.js preview --port $P --strictPort --host 127.0.0.1 > $O/prev-$n.log 2>&1 & S=$!; trap 'kill $S 2>/dev/null' EXIT
for i in $(seq 60); do curl -s -o /dev/null http://127.0.0.1:$P/ && break; sleep 0.5; done
cd "$J/e2e"; echo "$n start $(date +%T)"
AB_URL=http://127.0.0.1:$P AB_OUT=$O/ab-$n timeout 1700 pnpm exec playwright test -c ab.config.ts --workers 1 --project=chromium "$@" > $O/part-$n.log 2>&1; echo "$n exit $? $(date +%T)"
grep -aE "✘|[0-9]+ (passed|failed|flaky|skipped)|Error:" $O/part-$n.log | sort -u | cut -c1-220 | tail -30
