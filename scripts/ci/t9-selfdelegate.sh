#!/usr/bin/env bash
# CI: probe cgroup v2 and try self-delegation, then run the t9 arm.
# Called by .github/workflows/ci.yml (non-blocking job). Env from the workflow:
# BWOC_T9_RUN_BOMBS is set here, not required by the caller.
set -eo pipefail

set -x
uname -a
cat /sys/fs/cgroup/cgroup.controllers || true
cat /proc/self/cgroup || true
stat -fc '%T' /sys/fs/cgroup || true
# Log whether a user systemd manager is reachable for `systemd-run --user
# --scope -p Delegate=yes`; we do not assume its absence.
if systemctl --user show-environment >/dev/null 2>&1; then
  echo "user systemd session present — attempting a delegated user scope"
  systemd-run --user --scope -p Delegate=yes -- \
    env BWOC_T9_RUN_BOMBS=1 cargo test -p bwoc-harness --test cgroup_pids \
      -- --test-threads=1 --nocapture
else
  echo "no reachable user systemd session — running the arm directly; the harness"
  echo "runs its own delegation dance and LOUD-skips if no subtree is writable"
  BWOC_T9_RUN_BOMBS=1 cargo test -p bwoc-harness --test cgroup_pids \
    -- --test-threads=1 --nocapture
fi
