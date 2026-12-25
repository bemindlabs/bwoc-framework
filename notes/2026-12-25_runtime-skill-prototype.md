# 2026-12-25 — Runtime skill prototype

Should a BWOC skill be something the runtime executes rather than a Markdown file the model may read? One skill, `severity-scoring`, was built both ways and measured.

## What changed

- `bwoc-harness --skill <dir>` loads a skill whose `manifest.toml` has a `[runtime]` table as the tool `skill__<name>`.
- The script runs in the isolated turn-executor: bytes read once at load, no shell, arguments as JSON on stdin, no network, no worktree unless `files = "worktree"`. No jail, no run.
- On Linux a skill with `files = "none"` may run on an untrusted turn. Without this it was denied as soon as the agent had read any file.
- `prototypes/runtime-skill/` holds the skill, fixtures, runner and raw results.

## Result

Runs where every check passed, share of exact CVSS scores, median seconds.

| Model | Input | none | md | md + formula | runtime |
|---|---|---|---|---|---|
| `deepseek-v4.1-flash` (cloud) | vectors | 0/5, 77%, 158s | 4/5, 93%, 90s | 5/5, 100%, 80s | 5/5, 100%, 60s |
| `deepseek-v4.1-flash` (cloud) | prose | 0/5, 56%, 157s | 3/5, 80%, 87s | 3/5, 90%, 102s | 5/5, 100%, 74s |
| `qwen3-coder` 30B (CPU) | vectors | 0/1, 0%, 218s | 0/3, 0%, 322s | - | 2/2, 100%, 170s |
| `qwen3-coder` 30B (CPU) | prose | - | 0/2, 25%, 297s | - | 0/2, 38%, 381s |

The control task (an unrelated edit) passed 5/5 in every arm on the large model. One large-model `none` run on prose hit the turn limit; its score is left out of the share.

- Expected scores come from the `cvss` Python library, not from the skill. The skill matches it on all 2,592 base vectors.
- `none` cannot know our SLA table, so it cannot pass in full. Compare `runtime` with `md`.
- The tool fixes arithmetic, not interpretation: with prose input the small model's wrong scores each match one misread metric. That is inferred from the scores; the eval does not record tool calls.
- Every arm runs under the harness's untrusted-turn gate, so the document arms could not run a script of their own. A backend with a free shell may close part of the gap.
- One skill, two models, few repeats on the small one.

## Decisions

- Only the part that must compute or be enforced becomes runtime. Local facts stay as text; general advice should go.
- The `docs/en/SKILLS.en.md` contract is unchanged. This is not shipped and has no remembered trust decision yet.

## Bugs surfaced, not fixed

- `--mcp` tools never run on unix: the turn-executor denies every tool outside the default registry (since #238). Confirmed on Linux with a fake server: the tool is offered, the call is refused. `HARNESS.en.md` still describes it as working.
