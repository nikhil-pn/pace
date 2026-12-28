#!/usr/bin/env python3
"""Weekly chicken prices from three grocery apps in Kochi, India.

Usage:  python3 data/build_kochi.py history.jsonl > data/kochi.csv

The input is our own price log (one JSON object per listing per check, July to
November 2026). It is not public; only these medians are. The apps are named A,
B and C. One product is compared: plain chicken curry cut in 400 to 600 g packs,
in rupees per kilogram. A day's price for an app is the median over its listings.

Rounds are Fridays. An app with no price that Friday repeats its last one, dated
with the day it was seen, which is what a reporter that stopped checking does.
"""
import csv
import datetime
import json
import statistics
import sys
from collections import defaultdict

APPS = {"zepto": "App A", "instamart": "App B", "blinkit": "App C"}
NOT_PLAIN = ("kadaknath", "country", "combo", "masala", "marinat", "boneless", "+")
IST = datetime.timezone(datetime.timedelta(hours=5, minutes=30))


def plain_curry_cut(row):
    name = row["name"].lower()
    return (
        "chicken" in name
        and "curry cut" in name
        and not any(word in name for word in NOT_PLAIN)
        and 400 <= (row.get("weightInGms") or 0) <= 600
    )


def main(path):
    listings = defaultdict(list)
    with open(path, encoding="utf-8") as handle:
        for line in handle:
            row = json.loads(line)
            if row.get("outOfStock") or not row.get("pricePerKg"):
                continue
            if row["platform"] in APPS and plain_curry_cut(row):
                seen = datetime.datetime.fromisoformat(row["ts"].replace("Z", "+00:00"))
                key = (APPS[row["platform"]], seen.astimezone(IST).date())
                listings[(*key, row.get("variantId") or row["name"])].append(row["pricePerKg"])

    per_listing = defaultdict(list)
    for (app, day, _), prices in listings.items():
        per_listing[(app, day)].append(statistics.median(prices))
    daily = {key: statistics.median(prices) for key, prices in per_listing.items()}

    days = [day for _, day in daily]
    friday = min(days) + datetime.timedelta(days=(4 - min(days).weekday()) % 7)
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["date", "source", "observed", "CHICKEN"])
    while friday <= max(days):
        for app in APPS.values():
            seen = max(day for name, day in daily if name == app and day <= friday)
            out.writerow([friday, app, seen, f"{daily[(app, seen)]:g}"])
        friday += datetime.timedelta(days=7)


if __name__ == "__main__":
    main(sys.argv[1])
