#!/usr/bin/env bash
# Creates an isolated git worktree + private build dir for one agent task (fallback when the harness
# cannot create one with isolation: "worktree").
#
# Usage: bash scripts/new-worktree.sh <task-id> [base-branch]     e.g. bash scripts/new-worktree.sh P1.3
#        bash scripts/new-worktree.sh --remove <task-id>          removes worktree, branch (if merged) and target dir
set -Eeuo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
WT_BASE="$(dirname "$ROOT")/BidCad-wt"
usage() { sed -n '2,6p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'; }

case "${1:-}" in
  -h|--help|"") usage; exit 0 ;;
  --remove)
    id="${2:?task id required}"
    git -C "$ROOT" worktree remove --force "$WT_BASE/$id" 2>/dev/null || true
    git -C "$ROOT" worktree prune
    git -C "$ROOT" branch -d "agent/$id" 2>/dev/null || echo "branch agent/$id kept (not merged or absent)"
    rm -rf "$HOME/.cache/bidcad/targets/$id" "$HOME/.cache/bidcad/work/$id"
    echo "removed worktree, target and work dir for $id"; exit 0 ;;
esac

id="$1"; base="${2:-main}"
[[ "$id" =~ ^[A-Za-z0-9._-]+$ ]] || { echo "invalid task id: $id" >&2; exit 2; }
mkdir -p "$WT_BASE"
if git -C "$ROOT" show-ref --quiet "refs/heads/agent/$id"; then
  git -C "$ROOT" worktree add "$WT_BASE/$id" "agent/$id"
else
  git -C "$ROOT" worktree add -b "agent/$id" "$WT_BASE/$id" "$base"
fi
git -C "$WT_BASE/$id" config core.fileMode false
mkdir -p "$HOME/.cache/bidcad/targets/$id" "$HOME/.cache/bidcad/work/$id"
: > "$HOME/.cache/bidcad/work/$id/pids"
cat <<EOF
worktree: $WT_BASE/$id   (branch agent/$id from $base)
export BIDCAD_TASK=$id
export BIDCAD_WORK=$HOME/.cache/bidcad/work/$id
export CARGO_TARGET_DIR=$HOME/.cache/bidcad/targets/$id
export CARGO_BUILD_JOBS=4
EOF
