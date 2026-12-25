O=~/.cache/bidcad/work/orchestrator; J="/media/dikay/Disco F/BidCad/.claude/worktrees/join"
cp -p $O/tools/ab.config.ts "$J/e2e/"
( cd "$J/e2e"; BIDCAD_CSP_PORT=47333 node support/csp-server.ts > $O/csp.log 2>&1 & C=$!; trap 'kill $C 2>/dev/null' EXIT
  for i in $(seq 60); do curl -s -o /dev/null http://127.0.0.1:47333/healthz && break; sleep 0.5; done
  BIDCAD_CSP_PORT=47333 bash $O/tools/part.sh p6 47332 csp )
rm -f "/media/dikay/Disco F/BidCad/.claude/worktrees/join/e2e/ab.config.ts"
cd "$J"; pnpm -r typecheck > $O/ts-ty.log 2>&1; echo "types $?"; pnpm biome ci > $O/ts-bi.log 2>&1; echo "biome $?"; date +%T
