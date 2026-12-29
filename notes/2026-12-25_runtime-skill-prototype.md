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

## Second pass — schema 0.2

The first pass left the tool schema with one short example and no meaning for any metric. Skill 0.2 adds that meaning: what `N/A/L/P` mean for `AV`, `L/H` for `AC`, `N/L/H` for `PR`, `N/R` for `UI`, `U/C` for `S`, `N/L/H` for `C`, `I`, `A`. Only the `runtime` arm changes, so only it was re-run.

| Model | Input | v0.1 | v0.2 |
|---|---|---|---|
| `deepseek-v4.1-flash` (cloud) | prose | 5/5, 100%, 74s | 3/3, 100%, 12s |
| `qwen3-coder` 30B (CPU) | prose | 0/2, 38%, 381s | 0/2, 50%, 234s |
| `qwen3-coder` 30B (CPU) | vectors | 2/2, 100%, 170s | 2/2, 100%, 240s |

- P4's `AV:A` is now read correctly, and P3 holds. P1 regressed from 7.1 to 6.3, which `UI:R` or `AV:A` alone would each explain, so the misread moved rather than went away.
- Two rounds per cell on the small model; both v0.2 prose rounds scored 50%. The share of *all* checks passed went the other way, 79% to 67%. *(Corrected 2026-12-26: the table showed that 67% as the exact-score share.)*
- The metric text is worth keeping — it costs six lines and is the part a tool can enforce — but it does not make a 30B model read prose correctly. That reinforces the first-pass decision; it does not change it.

## Third pass — the same metric text, as markdown

The second pass could not say whether the gain came from the metric text or from its living inside the tool. `arms/md-metrics` is `arms/md` plus that same text written as prose — one variable, still no formula.

| Model | Input | md | md + metrics | runtime |
|---|---|---|---|---|
| `deepseek-v4.1-flash` (cloud) | prose | 3/5, 80%, 87s | 2/3, 92%, 31s | 3/3, 100%, 12s |
| `deepseek-v4.1-flash` (cloud) | vectors | 4/5, 93%, 90s | 2/3, 100%, 35s | 5/5, 100%, 60s |
| `qwen3-coder` 30B (CPU) | prose | 0/2, 25%, 297s | 0/4: 25%, 0%, 25%, one harness error | 0/2, 38%, 381s |
| `qwen3-coder` 30B (CPU) | vectors | 0/3, 0%, 322s | 0/2, 0%, 68s | 2/2, 100%, 170s |

- **Large model: the text is the value.** With the metric meanings as prose it comes close to the runtime arm on prose (92% against 100%, 3 rounds each), so the first pass's "runtime beats md" was mostly md being under-informed, not markdown being the wrong medium.
- One vectors round in that arm scored every finding right and still failed: it wrote `severity=High` for a 6.5, which is the mechanical label step, not the reading of the finding.
- **Small model: text is not the value, shape is.** Six md-metrics runs (4 prose, 2 vectors) produced two scored attempts, 25% each; three were malformed — the example ids `X1…X4` copied verbatim from the task prompt, and twice no file written at all — and one hit a harness error. Under the same conditions all four runtime runs were well formed. The tool constrains the output shape; a longer document does not.
- The md-metrics arm is eleven lines longer than md, and the malformed runs are consistent with a 30B model with the task pushed further into a long prompt. Small n: treat the local column as a direction, not a rate.

## Decisions

- Only the part that must compute or be enforced becomes runtime. Local facts stay as text; general advice should go.
- Text and the tool do different jobs: text carries what the model must *know*, a tool carries what the model must *get right*. The third pass shows the first claim holds for a large model; for a small one, a tool's value is that it fixes the output's shape even when the reading is still wrong.
- The `docs/en/SKILLS.en.md` contract is unchanged. This is not shipped and has no remembered trust decision yet.

## Bugs surfaced, not fixed

- `--mcp` tools never run on unix: the turn-executor denies every tool outside the default registry (since #238). Confirmed on Linux with a fake server: the tool is offered, the call is refused. `HARNESS.en.md` still describes it as working.
