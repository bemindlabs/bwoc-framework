#!/usr/bin/env bash
# CI: the binding t9 cgroup pids.max proof, called by .github/workflows/ci.yml.
# Env from the workflow: BWOC_T9_EXPECT_ENFORCE=1, so a skip is a failure.
set -eo pipefail

# ONE step / ONE process, by design. The harness consumes a delegated
# subtree that — like production under systemd `Delegate=yes` — holds ONLY
# its own process; its move-self→enable dance then frees the cgroup so
# `+pids` can be set (the "no internal process" rule). We therefore must
# run the test binary as the SOLE process in `agent`: a plain `cargo test`
# would leave cargo co-resident there, so the harness's move-self would not
# empty `agent` and `+pids` would EBUSY. So: build above, then `exec` the
# test binary directly (it replaces the shell ⇒ no cargo parent in
# `agent`). The container's cgroup-ns root `0::/` co-hosts the container's
# other processes, so we first drain it into an `init` leaf (privileged ⇒
# same-uid root, movable) and enable `pids` for root's children.

set -ex
mount | grep -i cgroup || true
cat /sys/fs/cgroup/cgroup.controllers
cat /proc/self/cgroup
mkdir -p /sys/fs/cgroup/init /sys/fs/cgroup/agent
for p in $(cat /sys/fs/cgroup/cgroup.procs); do
  echo "$p" > /sys/fs/cgroup/init/cgroup.procs 2>/dev/null || true
done
# Anything still listed here could not be moved and will make the
# `+pids` write below fail with EBUSY — print it so the cause is visible.
echo "left in cgroup-ns root after drain:"; cat /sys/fs/cgroup/cgroup.procs
echo '+pids' > /sys/fs/cgroup/cgroup.subtree_control
grep -qw pids /sys/fs/cgroup/agent/cgroup.controllers
# Locate the freshly-built test binary. Cargo has moved it from `deps/`
# to `build/<pkg>/<hash>/out/`, so search (newest first) instead of naming the folder.
BIN="$(find target/debug -type f -perm -u+x -name 'cgroup_pids-*' -printf '%T@ %p\n' | sort -rn | head -1 | cut -d' ' -f2-)"
test -x "$BIN"
# Land THIS shell in `agent`, then REPLACE it with the test binary so the
# binary is the only process there (its parent runner stays in `init`).
echo $$ > /sys/fs/cgroup/agent/cgroup.procs
cat /proc/self/cgroup
exec "$BIN" --test-threads=1 --nocapture
