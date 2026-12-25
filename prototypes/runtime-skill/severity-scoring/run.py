"""CVSS v3.1 base score, severity and SLA. JSON on stdin, JSON on stdout."""
import json
import sys

WEIGHTS = {
    "AV": {"N": 0.85, "A": 0.62, "L": 0.55, "P": 0.2},
    "AC": {"L": 0.77, "H": 0.44},
    "PR": {"N": 0.85, "L": 0.62, "H": 0.27},
    "UI": {"N": 0.85, "R": 0.62},
    "S": {"U": 0.0, "C": 0.0},
    "C": {"H": 0.56, "L": 0.22, "N": 0.0},
    "I": {"H": 0.56, "L": 0.22, "N": 0.0},
    "A": {"H": 0.56, "L": 0.22, "N": 0.0},
}
PR_CHANGED = {"N": 0.85, "L": 0.68, "H": 0.5}
LEVELS = [
    (9.0, "Critical", "24h"),
    (7.0, "High", "7d"),
    (4.0, "Medium", "30d"),
    (0.1, "Low", "90d"),
    (0.0, "Informational", "none"),
]


def parse(vector: str) -> dict[str, str]:
    parts = [p for p in vector.strip().split("/") if p and not p.startswith("CVSS:")]
    metrics: dict[str, str] = {}
    for part in parts:
        key, _, value = part.partition(":")
        if key not in WEIGHTS or value not in WEIGHTS[key] or key in metrics:
            raise ValueError(f"bad metric `{part}`")
        metrics[key] = value
    missing = [k for k in WEIGHTS if k not in metrics]
    if missing:
        raise ValueError(f"missing {', '.join(missing)}")
    return metrics


def roundup(value: float) -> float:
    scaled = round(value * 100000)
    return scaled / 100000 if scaled % 10000 == 0 else (scaled // 10000 + 1) / 10


def base_score(m: dict[str, str]) -> float:
    changed = m["S"] == "C"
    iss = 1 - (1 - WEIGHTS["C"][m["C"]]) * (1 - WEIGHTS["I"][m["I"]]) * (1 - WEIGHTS["A"][m["A"]])
    impact = 7.52 * (iss - 0.029) - 3.25 * (iss - 0.02) ** 15 if changed else 6.42 * iss
    if impact <= 0:
        return 0.0
    pr = (PR_CHANGED if changed else WEIGHTS["PR"])[m["PR"]]
    exploit = 8.22 * WEIGHTS["AV"][m["AV"]] * WEIGHTS["AC"][m["AC"]] * pr * WEIGHTS["UI"][m["UI"]]
    return roundup(min((1.08 if changed else 1.0) * (impact + exploit), 10.0))


def score(finding: dict[str, str]) -> dict[str, object]:
    try:
        value = base_score(parse(finding["vector"]))
    except (KeyError, ValueError) as err:
        return {"id": finding.get("id"), "error": str(err)}
    label, sla = next((lab, sla) for floor, lab, sla in LEVELS if value >= floor)
    return {"id": finding["id"], "score": value, "severity": label, "sla": sla}


if __name__ == "__main__":
    print(json.dumps({"results": [score(f) for f in json.load(sys.stdin)["findings"]]}))
