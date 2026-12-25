---
name: resource-hygiene
description: Use at the end of every task, before every report, after every gate run, and whenever builds, dev servers, browsers or Docker stacks were started. Gives the exact commands to remove temp files, stop processes, reap zombies, delete private cargo targets, prune caches and clean only BidCad-labelled Docker resources.
---

# Resource Hygiene

Owner rule (plan.md §9): when agents run in parallel and the project is dockerized, **every agent AND the orchestrator**
must clean the resources they used. No temp files left, RAM freed from what is no longer needed (stop the processes), no
zombie or orphan shells/processes, good use of device resources and storage, useless caches always cleared.

Machine: Linux, 8 cores, 16 GB RAM. The repo is on an NTFS (fuseblk) disk at `/media/dikay/Disco F`; build outputs live on the
Linux filesystem under `$HOME/.cache/bidcad/`. Docker resources carry the label `com.bidcad.project=bidcad`.

Core principle: **only clean what you created.** Never use broad kills (`pkill node`, `killall chrome`), never `docker system prune`
or any unlabelled prune, never `rm -rf` outside paths you own. Other agents and the owner's own programs share this machine.

---

## 1. Track what you start (do this at the beginning)

Create a private work area and a PID ledger so cleanup is exact.

```bash
TASK_ID="<task-id>"                          # e.g. P1.3, or "orchestrator"
export BIDCAD_WORK="$HOME/.cache/bidcad/work/$TASK_ID"
export CARGO_TARGET_DIR="$HOME/.cache/bidcad/targets/$TASK_ID"
mkdir -p "$BIDCAD_WORK" "$CARGO_TARGET_DIR"
: > "$BIDCAD_WORK/pids"                      # ledger of PIDs you started
```

When you start a long-lived process, record it:

```bash
pnpm --filter web dev > "$BIDCAD_WORK/vite.log" 2>&1 &
echo $! >> "$BIDCAD_WORK/pids"
```

Prefer `setsid` for process groups so the whole tree can be killed: `setsid pnpm dev & echo $! >> pids` and later `kill -- -<pgid>`.
Put every scratch file in `$BIDCAD_WORK` or in the session scratchpad directory (never loose in the repo or `/tmp`).
If you must use `mktemp`, use `mktemp -d -p "$BIDCAD_WORK"`.

---

## 2. Temp files

```bash
# Your private work area (logs, screenshots, downloads, scratch outputs)
rm -rf "$BIDCAD_WORK"

# Session scratchpad items you created (path comes from the harness; list before deleting)
ls -la "<scratchpad dir>"; rm -rf "<scratchpad dir>/<items you created>"

# /tmp items YOU created (identify by owner and name; never wildcard-delete other people's files)
find /tmp -maxdepth 1 -user "$USER" -name 'bidcad-*' -mmin +0 -print     # review
find /tmp -maxdepth 1 -user "$USER" -name 'bidcad-*' -exec rm -rf {} +

# Untracked junk inside the repo/worktree (REVIEW first; -n is a dry run)
git clean -nd
git clean -fd -- <path-you-own>            # only for paths you own, after reviewing the dry run
```

Playwright artifacts (read them, then remove):

```bash
rm -rf test-results playwright-report blob-report e2e/.cache e2e/test-results
```

Other typical leftovers: `*.log` you wrote, downloaded archives (`*.tar.gz`, `*.zip`), generated DXF/PNG/PDF outputs from tests,
`core` dumps, `.orig`/`.rej` files, wasm build intermediates outside the target dir, `*.profraw`.

---

## 3. Processes

### 3.1 Kill exactly what you started

```bash
# From the ledger (children first via process group, then the PID)
while read -r pid; do
  [ -n "$pid" ] || continue
  if kill -0 "$pid" 2>/dev/null; then
    kill -TERM -- "-$pid" 2>/dev/null || kill -TERM "$pid" 2>/dev/null
  fi
done < "$BIDCAD_WORK/pids"
sleep 2
while read -r pid; do                         # escalate only if still alive
  [ -n "$pid" ] && kill -0 "$pid" 2>/dev/null && kill -KILL -- "-$pid" 2>/dev/null || kill -KILL "$pid" 2>/dev/null
done < "$BIDCAD_WORK/pids"
```

### 3.2 Find candidates (what BidCad work typically leaves behind)

Inspect first, kill by PID. The list: vite, node (pnpm/tsx/vitest), cargo, rustc, wasm-bindgen, wasm-opt, Playwright browsers, bidcad-server, bidcad-cli, postgres containers.

```bash
ps -eo pid,ppid,etimes,stat,rss,cmd --sort=-rss | \
  grep -E 'vite|vitest|pnpm|node |cargo|rustc|rust-analyzer|wasm-bindgen|wasm-opt|chrom|firefox|webkit|playwright|bidcad-server|bidcad-cli|nextest|trunk' | \
  grep -v grep | head -40

# Restrict to processes whose command line mentions your task or worktree
pgrep -af "$CARGO_TARGET_DIR|BidCad-wt/$TASK_ID|agent/$TASK_ID"

# Playwright browsers started from your run
pgrep -af 'ms-playwright' | head
```

Decide per PID whether it is yours (started in your session, command line points to your worktree/target dir/ports). Kill with
`kill -TERM <pid>`; wait 2 s; `kill -KILL <pid>` only if still alive. Listening ports are a good ownership clue:

```bash
ss -ltnp 2>/dev/null | grep -E ':(5173|4173|3000|8080|9222|5432|9323)\b'
```

### 3.3 Zombies and orphans

```bash
# Zombies (state Z)
ps -eo pid,ppid,stat,cmd | awk '$3 ~ /Z/'

# Orphans re-parented to init/systemd that belong to you (ppid 1, started from your tree)
ps -eo pid,ppid,stat,etimes,cmd | awk '$2==1' | grep -E 'vite|node|cargo|rustc|chrom|playwright|bidcad' | grep -v grep
```

A zombie cannot be killed itself; it needs its parent to `wait()`. Reap it through the parent:

```bash
ZPPID=$(ps -o ppid= -p <zombie-pid> | tr -d ' ')
ps -o pid,cmd -p "$ZPPID"            # confirm the parent is yours
kill -CHLD "$ZPPID"                   # ask it to reap
sleep 1; ps -p <zombie-pid> >/dev/null && kill -TERM "$ZPPID"   # parent yours and stuck: terminate it, init reaps the zombie
```

Never kill a parent that is not yours (e.g. the owner's desktop session, the harness, `systemd`, `dockerd`). If a zombie's parent
is not yours, just report it.

Stray shells: `ps -eo pid,ppid,etimes,cmd | grep -E 'bash -c|sh -c' | grep -v grep` — kill only shells whose command line is a command you launched.

---

## 4. Cargo and build outputs

```bash
# Delete your private target dir (agents: ALWAYS at task end; multi-GB)
rm -rf "$HOME/.cache/bidcad/targets/$TASK_ID"

# Orchestrator: remove targets of finished tasks, keep the gate target if another gate run is imminent
ls -1 "$HOME/.cache/bidcad/targets"
du -sh "$HOME/.cache/bidcad/targets"/* 2>/dev/null | sort -h
# Remove all except active tasks:
for d in "$HOME/.cache/bidcad/targets"/*; do
  name=$(basename "$d"); [ "$name" = gate ] && continue
  # delete only when no process references it
  pgrep -f "$d" >/dev/null || rm -rf "$d"
done
```

Never leave a `target/` directory inside the repo or a worktree. If one exists on NTFS, delete it (`rm -rf target`) and fix the env.
Incremental stale artifacts: `cargo clean --target-dir "$CARGO_TARGET_DIR"` is the same as deleting the dir; prefer `rm -rf`.
Registry/git caches (`~/.cargo/registry`, `~/.cargo/git`) are shared; clean them only in `--deep` mode, scheduled by the orchestrator.

## 5. Node, pnpm and Playwright caches

```bash
pnpm store prune                                # removes unreferenced packages from the global store
rm -rf node_modules/.vite node_modules/.cache   # in your worktree
rm -rf apps/web/dist apps/web/.vite packages/*/dist .turbo   # generated outputs of your worktree, if not tracked
npx --no-install playwright --version >/dev/null 2>&1 && true
rm -rf "$HOME/.cache/ms-playwright-go" 2>/dev/null          # only if no run is active
```

Worktree `node_modules` are heavy: when the worktree is removed they go away with it (`git worktree remove --force`). Do not
delete `~/.cache/ms-playwright` browsers on a normal task end (re-download cost); `--deep` may do it when disk is low.

---

## 6. Docker (only labelled resources)

Every BidCad container, volume, network and image has label `com.bidcad.project=bidcad` (set in `docker/compose.yaml` and in
`docker build --label`). Cleanup is by that label ONLY.

```bash
# Stop test stacks and their volumes
docker compose -f docker/compose.yaml --project-name "bidcad-$TASK_ID" down -v --remove-orphans

# Anything labelled that is still around
docker ps -a --filter "label=com.bidcad.project=bidcad"
docker rm -f $(docker ps -aq --filter "label=com.bidcad.project=bidcad") 2>/dev/null
docker volume rm $(docker volume ls -q --filter "label=com.bidcad.project=bidcad") 2>/dev/null
docker network prune -f --filter "label=com.bidcad.project=bidcad"
docker container prune -f --filter "label=com.bidcad.project=bidcad"
docker volume prune -f --filter "label=com.bidcad.project=bidcad"
docker image prune -f --filter "label=com.bidcad.project=bidcad"          # dangling labelled images
docker builder prune -f --filter "label=com.bidcad.project=bidcad" 2>/dev/null || true
```

Forbidden: `docker system prune`, `docker image prune -a` without the label filter, `docker volume prune` without the filter,
`docker rm -f $(docker ps -aq)`, killing `dockerd`. If the compose stack is not the agent's (the persistent dev Postgres of the
orchestrator), do not stop it; use a per-task project name (`bidcad-<task-id>`) for stacks you start.
Testcontainers-style containers must be started with the label; if you find unlabelled BidCad containers, report them rather than delete.

---

## 7. Disk and memory checks

```bash
df -h "$HOME" "/media/dikay/Disco F" /tmp | cat
du -sh "$HOME/.cache/bidcad" "$HOME/.cargo/registry" "$HOME/.local/share/pnpm" 2>/dev/null
free -h
ps -eo pid,rss,cmd --sort=-rss | head -8
swapon --show
docker system df 2>/dev/null | cat       # read-only, safe
```

Thresholds: free on `$HOME` < 15 GB or available RAM < 3 GB or any swap use -> stop dispatching, clean targets, run
`scripts/cleanup.sh --deep` (orchestrator only).

---

## 8. `scripts/cleanup.sh` modes

| Mode | Who | What it does |
|---|---|---|
| `--check` | everyone, any time | Read-only report: BidCad-related processes (by pattern and by worktree path), zombies, orphans, target dirs and sizes, labelled containers/volumes, `/tmp/bidcad-*`, disk and RAM. Exit code 1 if anything leaks. Deletes nothing. |
| `--agent <task-id>` | specialist at task end | Kills processes referencing the task's worktree/target dir/ledger, removes `$HOME/.cache/bidcad/work/<task-id>` and `targets/<task-id>`, removes `test-results`/`playwright-report` in the worktree, `docker compose -p bidcad-<task-id> down -v`, then runs `--check` for that task. |
| `--gate` | orchestrator, last gate stage | Everything in `--agent` for the `gate` target, `pnpm store prune`, labelled docker cleanup, removes finished-task targets, reaps zombies of its own children, prints a before/after of disk and RAM. |
| `--deep` | orchestrator only, scheduled, when no agent is running | `--gate` plus: stale cargo registry/git caches (`cargo cache -a` if installed, else old `~/.cargo/registry/cache` >30 d), old Playwright browsers not matching the installed version, labelled docker image prune (all unused labelled images), old logs in `$HOME/.cache/bidcad/logs` >14 d, `git worktree prune`, `git gc --auto`. |

If `scripts/cleanup.sh` does not exist yet (before P0.5), run the manual commands in this skill and record the gap in the report.
Every mode is idempotent and prints exactly what it removed. Run `--check` before and after to prove the delta.

---

## 9. Final "before you report" checklist (specialists)

- [ ] Every process in `$BIDCAD_WORK/pids` is dead; `pgrep -af "$TASK_ID"` shows nothing of mine
- [ ] No vite/node/cargo/rustc/wasm-bindgen/playwright browser/bidcad-server left from my run
- [ ] No zombies whose parent is mine: `ps -eo pid,ppid,stat,cmd | awk '$3 ~ /Z/'`
- [ ] `$BIDCAD_WORK` removed; scratchpad items removed; no `/tmp/bidcad-*` of mine
- [ ] `$HOME/.cache/bidcad/targets/<task-id>` deleted
- [ ] `test-results/`, `playwright-report/`, screenshots, traces, downloaded archives deleted
- [ ] `git status --short` shows only intended changes (no stray logs, outputs, binaries)
- [ ] Docker: my compose project `down -v`; no labelled leftovers (`docker ps -a --filter label=com.bidcad.project=bidcad`)
- [ ] `scripts/cleanup.sh --agent <task-id>` output pasted in the handoff report
- [ ] `free -h` and `df -h` show no regression compared to the start

## 10. Orchestrator checklist (after each gate/merge cycle and at session end)

- [ ] `scripts/cleanup.sh --gate` executed; output kept in the BITACORA entry (one line)
- [ ] All worktrees of merged/abandoned tasks removed: `git worktree list`, `git worktree remove --force <path>`, `git worktree prune`, `git branch -d agent/<task-id>`
- [ ] All finished-task target dirs deleted; gate target deleted at session end
- [ ] No Playwright browsers or dev servers running; ports 5173/4173/8080/5432 free of my processes
- [ ] Labelled docker resources removed (except the dev Postgres if explicitly kept, noted in the log)
- [ ] Zombie check clean; if a zombie's parent is not mine, noted
- [ ] `scripts/cleanup.sh --deep` scheduled when disk < 15 GB free or weekly, with no agent running
- [ ] Verified agents' reports contained their cleanup output; missing -> ask them to clean and re-report

## 11. Pitfalls

- `pkill -f node` or `killall chrome`: kills the owner's browsers and other agents' work. Use PIDs and paths.
- Deleting `CARGO_TARGET_DIR` while a build (yours) is still running: kill the build first.
- Forgetting that `cargo watch`, `vite`, `vitest --watch`, `playwright --ui` never exit: never start watchers in agent tasks unless essential, and always record the PID.
- `docker compose down` without `-v` leaves named volumes; without `--remove-orphans` leaves containers.
- Cleaning in the main tree while a merge is ongoing; run cleanup after the merge/gate completes.
- Treating NTFS leftovers (`target/`, `node_modules`) as harmless: they cost a lot and slow `git status`; remove them.
- Piping destructive commands through unreviewed `$(...)` expansions: print first, then delete.

## Disk budget (REGLAS D-15)
- Before any full build: `df -h ~` — stop and clean if free space < 8 GB.
- Rust: `CARGO_INCREMENTAL=0`, dev/test profiles `debug = 0`, one integration-test binary per crate (`tests/all/main.rs`), private target dir < 10 GB (`du -sh $CARGO_TARGET_DIR`).
- Never leave `debug/incremental` or stale test binaries behind; delete the whole private target dir at task end.

## Scratch files (shared scratchpad warning)
The session scratchpad directory is shared by every agent of the session. Never write there: put scratch files in
`$HOME/.cache/bidcad/work/<task-id>/` (created at task start, deleted at task end) so agents cannot overwrite each other's files.

## `rm` with a variable hangs an agent
The safety check of the tools holds an `rm` whose path begins with a variable (`rm -f $W/*.done`, `rm -rf "$BIDCAD_WORK"`) and asks a person. In a run without anybody the agent then waits for ever without a word. Write the full literal path (`rm -rf /home/<user>/.cache/bidcad/work/P1.3`), one file or folder of your own at a time; where this skill shows a variable in an `rm`, put the path in its place. The orchestrator looks every half hour whether each agent has written something, and at those that are silent with nothing in the queue.
