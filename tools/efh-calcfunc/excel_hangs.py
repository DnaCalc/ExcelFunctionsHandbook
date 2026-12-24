"""Copies the list of formulas that hang or crash Excel from a DnaCalc commit.

    python tools/efh-calcfunc/excel_hangs.py --dnacalc PATH --commit SHA

DnaCalc keeps the list in crates/calc-func/excel-hangs.json (cargo xtask excel-hangs). The copy, data/excel-hangs.json,
leaves out the formula and cells of the cases that end Excel, which the Handbook describes by pattern only.
"""

import argparse
import json
import subprocess
from pathlib import Path

SOURCE = "crates/calc-func/excel-hangs.json"
TARGET = Path(__file__).resolve().parents[2] / "data" / "excel-hangs.json"
KEPT = ("id", "title", "functions", "outcome", "status", "formula", "cells", "pattern", "answers_nearby", "avoid", "likely_cause", "readings")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--dnacalc", required=True)
    parser.add_argument("--commit", required=True)
    options = parser.parse_args()

    def git(*arguments):
        return subprocess.run(["git", "-C", options.dnacalc, *arguments], check=True, capture_output=True, encoding="utf-8").stdout

    commit = git("rev-parse", options.commit + "^{commit}").strip()
    cases = []
    for case in json.loads(git("show", f"{commit}:{SOURCE}"))["cases"]:
        # A case without a pattern is new from the fuzzer and not yet written up.
        if not case["pattern"]:
            print(f"{case['id']} is left out: not yet described")
            continue
        kept = {key: case[key] for key in KEPT if key in case}
        if case["outcome"] == "excel-ended":
            kept.pop("formula", None)
            kept.pop("cells", None)
        cases.append(kept)
    out = {"schema": "efh.excel-hangs/v1", "source": {"repository": "DnaCalc", "commit": commit, "path": SOURCE}, "cases": cases}
    TARGET.write_text(json.dumps(out, indent=1, ensure_ascii=False) + "\n", encoding="utf-8", newline="\n")
    print(f"{len(cases)} cases from {commit[:9]}")


if __name__ == "__main__":
    main()
