cd "/media/dikay/Disco F/BidCad/.claude/worktrees/join"; date +%T
pnpm --filter web build 2>&1 | tail -12; echo "web ${PIPESTATUS[0]} $(date +%T)"
