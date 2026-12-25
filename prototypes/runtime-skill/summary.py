"""Summarise results: summary.py results-*.jsonl"""
import json
import sys
from collections import defaultdict
from statistics import mean, median

groups: dict[tuple[str, str, str], list[dict]] = defaultdict(list)
for path in sys.argv[1:]:
    for line in open(path):
        row = json.loads(line)
        groups[row["model"], row["fixture"], row["arm"]].append(row)
print("model | fixture | arm | full pass | score | severity | sla | median s | median turns | errors")
for (model, fixture, arm), rows in sorted(groups.items()):
    ok = [r for r in rows if "error" not in r]
    kind = lambda k: f"{mean(r['kinds'].get(k, 0) for r in ok):.0%}" if ok and fixture != "control" else "-"
    print(model[:16], fixture, arm, f"{sum(r['passed'] for r in ok)}/{len(rows)}", kind("score"), kind("severity"),
          kind("sla"), median(r["secs"] for r in rows), median(r["turns"] for r in ok) if ok else "-",
          len(rows) - len(ok), sep=" | ")
