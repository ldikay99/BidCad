#!/bin/bash
# When did each agent of this session last write something? Those silent for more than 25 minutes with nothing in the queue are looked at.
S=~/.claude/projects/-media-dikay-Disco-F-BidCad/3bc41dee-fdac-4ba9-affe-d22f3cc7885e/subagents
for a in a62e26b6ddca42b6b:P11.45b adcc59bc2161d0c4b:P11.53 ac0203d3e8331a706:P15.14a a8bbafdc36608d81c:P15.5e aa87b60ab3a17de2b:attack-P15.2b; do f=$S/agent-${a%%:*}.jsonl; echo "$(( ($(date +%s) - $(stat -c %Y "$f")) / 60 )) min  ${a#*:}"; done
