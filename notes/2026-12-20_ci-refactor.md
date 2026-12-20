# 2026-12-20 — CI refactor: one Rust setup, scripts for the long steps

## What changed

- `.github/actions/rust-setup/action.yml` — a composite action wrapping `dtolnay/rust-toolchain@stable` (optional `components`, `targets`) and `Swatinem/rust-cache@v2` (skipped when `cache: false`).
- `ci.yml` (3 jobs), `cross-backend.yml` (2 jobs) and `release.yml` (build matrix) call it instead of repeating the pair. `ci.yml` was missing the cache in `quality` and `build-and-test`; both now get it through the action.
- `scripts/ci/t9-selfdelegate.sh` and `scripts/ci/t9-privileged.sh` hold the two long inline shells from `ci.yml`, with the design notes that sat beside them in the workflow.

## Decisions

- **Composite action, not a reusable workflow.** A reusable workflow would move jobs into another file and rename the required checks; a composite action keeps job names and branch protection untouched.
- **Scripts keep the runner's flags.** The steps ran under `bash -e -o pipefail`; each script sets `-eo pipefail` itself and keeps its own `set -x`, so behaviour does not change when invoked as `bash scripts/…`.
- **`cache: false` exists** so a future job that only reads can opt out without a second action.

## Status / deferred

- The PR's own CI exercises `ci.yml` end to end, including both t9 jobs. `release.yml` and `cross-backend.yml` do not run on pull requests: their use of the action is validated by YAML parsing and by reading, and their first real run is the next tag and the next nightly, respectively.
- The `env:` blocks (`CARGO_HTTP_MULTIPLEXING`, `CARGO_NET_RETRY`, `FORCE_JAVASCRIPT_ACTIONS_TO_NODE24`) are still repeated per workflow. A composite action's `env` applies only to its own steps, so sharing them needs repository variables; not done.
