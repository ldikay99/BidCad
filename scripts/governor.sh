#!/usr/bin/env bash
# Keeps BidCad build/test processes at the lowest CPU and IO priority so the owner's desktop stays usable (REGLAS R-35).
# Usage: bash scripts/governor.sh [--help]   (runs until killed; start with: nohup setsid bash scripts/governor.sh >/dev/null 2>&1 &)
[[ "${1:-}" == "--help" ]] && { sed -n 2,3p "$0"; exit 0; }
while true; do
  for pid in $(pgrep -u "$USER" -f 'BidCad|\.cache/bidcad|rustc|cargo|ms-playwright|wasm-opt|wasm-bindgen|/cc1|/ld |rust-lld|nextest|vitest|playwright|esbuild|rolldown|tsgo'); do
    case "$(ps -o comm= -p "$pid" 2>/dev/null)" in brave*|claude|Xorg|cinnamon*) continue ;; esac
    renice -n 19 -p "$pid" >/dev/null 2>&1
    ionice -c 3 -p "$pid" >/dev/null 2>&1
  done
  sleep 2
done
