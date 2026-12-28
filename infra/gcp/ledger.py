#!/usr/bin/env python3
"""Running total of Google Cloud benchmark costs, kept as gcp/ledger.csv on the branch bench-results.

  python3 infra/gcp/ledger.py spent  ledger.csv                 # prints the sum counted so far
  python3 infra/gcp/ledger.py append ledger.csv --run R --results DIR

`append` counts the measured cost (gcp-cost.json) or, without it, the run's upper bound
(gcp-plan.json): a run that crashed before measuring is charged in full.
"""
import argparse
import csv
import datetime
import json
import os
import sys

FIELDS = ["date_utc", "run", "upper_usd", "actual_usd", "counted_usd"]


def spent(path):
    if not os.path.exists(path):
        return 0.0
    with open(path) as f:
        return round(sum(float(r["counted_usd"]) for r in csv.DictReader(f)), 2)


def find(results, name):
    for root, _, files in os.walk(results):
        if name in files:
            with open(os.path.join(root, name)) as f:
                return json.load(f)
    return None


def append(path, run, results):
    plan, cost = find(results, "gcp-plan.json"), find(results, "gcp-cost.json")
    if plan is None and cost is None:
        print("no plan: the run was refused or never started, nothing to count")
        return
    upper = (cost or plan)["upper_usd"]
    actual = cost["actual_usd"] if cost else ""
    new = not os.path.exists(path)
    os.makedirs(os.path.dirname(path) or ".", exist_ok=True)
    with open(path, "a", newline="") as f:
        w = csv.DictWriter(f, fieldnames=FIELDS)
        if new:
            w.writeheader()
        w.writerow({"date_utc": datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%d %H:%M"),
                    "run": run, "upper_usd": upper, "actual_usd": actual,
                    "counted_usd": actual if actual != "" else upper})
    print(f"counted {actual if actual != '' else upper} USD for {run}; total {spent(path)}")


def main():
    p = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = p.add_subparsers(dest="cmd", required=True)
    sub.add_parser("spent").add_argument("ledger")
    a = sub.add_parser("append")
    a.add_argument("ledger")
    a.add_argument("--run", required=True)
    a.add_argument("--results", required=True)
    args = p.parse_args()
    if args.cmd == "spent":
        print(spent(args.ledger))
    else:
        append(args.ledger, args.run, args.results)


if __name__ == "__main__":
    sys.exit(main())
