"""Score each arm on each fixture. usage: run.py MODEL REPEATS JOBS OUT.jsonl [arm,...] [fixture,...]"""
import json
import os
import re
import subprocess
import sys
import tempfile
import time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).resolve().parent
HARNESS = Path(os.environ.get("HARNESS", HERE.parents[1] / "target/debug/bwoc-harness"))
LIMIT = 900
ARMS: dict[str, list[str]] = {
    "none": [],
    "md": ["--eval-agent", str(HERE / "arms/md")],
    "md-metrics": ["--eval-agent", str(HERE / "arms/md-metrics")],
    "md-formula": ["--eval-agent", str(HERE / "arms/md-formula")],
    "runtime": ["--skill", str(HERE / "severity-scoring")],
}


def one(model: str, arm: str, fixture: str, rep: int) -> dict[str, object]:
    row: dict[str, object] = {"model": model, "arm": arm, "fixture": fixture, "rep": rep}
    start = time.time()
    with tempfile.TemporaryDirectory(prefix="skill-eval-") as work:
        cmd = [str(HARNESS), "--backend", "ollama", "--endpoint", "http://127.0.0.1:11435/v1",
               "--model", model, "--eval", str(HERE / "fixtures" / fixture), "--json",
               "--max-iterations", "15", "--workdir", work, *ARMS[arm]]
        try:
            done = subprocess.run(cmd, capture_output=True, text=True, timeout=LIMIT, stdin=subprocess.DEVNULL)
        except subprocess.TimeoutExpired:
            return row | {"error": "timeout", "secs": LIMIT}
        row["secs"] = round(time.time() - start, 1)
        result = Path(work) / "result.txt"
        row["result"] = result.read_text(errors="replace")[:1500] if result.exists() else None
    try:
        res = json.loads(done.stdout[done.stdout.index("{"):])
    except ValueError:
        return row | {"error": (done.stderr or done.stdout)[-400:]}
    kinds: dict[str, list[bool]] = {}
    for check in res["checks"]:
        found = re.search(r"contain[s]? `\w+\.(\w+)=", check["detail"])
        kinds.setdefault(found[1] if found else "other", []).append(check["passed"])
    if row["result"] is None and fixture != "control":
        kinds = {"score": [False], "severity": [False], "sla": [False]}
    return row | {"score": round(res["score"], 3), "passed": res["passed"], "turns": res["turns"],
                  "kinds": {k: round(sum(v) / len(v), 3) for k, v in kinds.items()},
                  "final": res["final_response"][:300]}


if __name__ == "__main__":
    model, reps, jobs, out = sys.argv[1], int(sys.argv[2]), int(sys.argv[3]), Path(sys.argv[4])
    arms = sys.argv[5].split(",") if len(sys.argv) > 5 else list(ARMS)
    fixtures = sys.argv[6].split(",") if len(sys.argv) > 6 else ["vectors", "prose", "control"]
    plan = [(model, a, f, r) for r in range(reps) for f in fixtures for a in arms]
    with ThreadPoolExecutor(jobs) as pool, out.open("a") as sink:
        for row in pool.map(lambda p: one(*p), plan):
            sink.write(json.dumps(row, ensure_ascii=False) + "\n")
            sink.flush()
