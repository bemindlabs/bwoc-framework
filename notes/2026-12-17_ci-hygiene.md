# 2026-12-17 — CI hygiene

Cheaper, bounded, and serialised where it matters.

## What changed

- `ci.yml` gained a `concurrency` group: one run per pull request, cancelling a superseded one; a push to `main` queues instead of cancelling, so a merge always ends with a completed run.
- Every job has `timeout-minutes`: 10 (fence), 30 (fmt + clippy), 45 (build + test), 20 (both t9 cgroup jobs).
- The three Rust jobs use `Swatinem/rust-cache@v2`, as `bwoc-mcp` already did.
- `release.yml` gained `concurrency: release-<ref>` with `cancel-in-progress: false`, so a re-run for one tag cannot race the first for the same assets, and per-job time limits (10 / 45 / 15).
- The comment in `release.yml` claiming `softprops/action-gh-release@v2` runs here was stale — this workflow uploads no asset through that action. It now describes what is actually in the file.

## Decisions

- **Cancel only pull requests.** A cancelled `main` run leaves a merge looking untested; a queued one is cheap.
- **Never cancel a release.** The matrix attaches assets to a release that already exists; two concurrent runs would fight over the same names.
- **The privileged t9 job gets no cache.** It runs in the `rust:1` container, where `actions/checkout` and `dtolnay/rust-toolchain` are not the toolchain the job compiles with, and wiring `rust-cache` into a container job was not checked. It compiles cold on purpose rather than by assumption.

## Status / deferred

- `claude-review` fails at the action's first call (589 ms, no model turn, `is_error: true`) on every pull request since 08:50 UTC today. It is not a required check. The cause is on the action/secret side, not in the diff.
- `pages.yml` deploys the docs site; it already had its own `concurrency`.
