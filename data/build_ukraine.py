#!/usr/bin/env python3
"""Cuts the public WFP Ukraine food-price file down to the basket Pace replays.

Usage:  python3 data/build_ukraine.py wfp_food_prices_ukr.csv > data/ukraine.csv
Source: https://data.humdata.org/dataset/wfp-food-prices-for-ukraine (CC BY-IGO)
"""
import csv
import sys

CITIES = ["Kyiv", "Lviv", "Odesa"]
START = "2024-01"
# Column name -> (commodity, unit) in the WFP file
ITEMS = {
    "BREAD": ("Bread (high grade flour)", "KG"),
    "FLOUR": ("Wheat flour", "KG"),
    "RICE": ("Rice", "KG"),
    "BUCKWHEAT": ("Buckwheat", "KG"),
    "OIL": ("Oil (sunflower)", "L"),
    "SUGAR": ("Sugar", "KG"),
    "ONIONS": ("Onions", "KG"),
    "PORK": ("Meat (pork)", "KG"),
}


def main(path):
    wanted = {pair: name for name, pair in ITEMS.items()}
    table = {}
    with open(path, encoding="utf-8") as handle:
        for row in csv.DictReader(handle):
            name = wanted.get((row["commodity"], row["unit"]))
            if (
                name
                and row["market"] in CITIES
                and row["date"] >= START
                and row["pricetype"] == "Retail"
                and row["priceflag"] == "actual"
                and row["currency"] == "UAH"
            ):
                table.setdefault((row["date"], row["market"]), {})[name] = row["price"]
    out = csv.writer(sys.stdout, lineterminator="\n")
    out.writerow(["date", "source", "observed", *ITEMS])
    for (date, city), prices in sorted(table.items()):
        out.writerow([date, city, date, *(prices.get(name, "") for name in ITEMS)])


if __name__ == "__main__":
    main(sys.argv[1])
