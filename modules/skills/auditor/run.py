"""Not implemented yet.

`bwoc migrate --to 4` wrote this stub because `auditor` claims operations in
[contract].exposes but had no runtime. Replace this body with the real
implementation; until then the skill fails instead of pretending.
"""
import json
import sys

try:
    json.load(sys.stdin)
except Exception:
    pass

print("error: auditor is not implemented yet (see SPEC.md)", file=sys.stderr)
sys.exit(2)
