# 2026-12-22 — `bwoc eval --agent` (HV3-4 prerequisite)

HV3-4 gates a drafted prompt or policy patch on the eval suite before and after.
`eval` used a fixed system prompt and allowed everything, so it could not see
either change. With `--agent <dir>` it uses that agent's instructions and policy.

## Status / deferred

- Drafting the patches is not built: what writes them, and which fixtures gate
  them, is undecided.
- Unknown rubric keys are ignored, so a misspelled rubric passes with zero
  checks. Not changed here.
