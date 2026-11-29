"""Recompute comparable unemployment and frozen investment diagnostics from local FRED CSVs."""
from __future__ import annotations

import csv
from pathlib import Path
import hashlib
import math

ROOT = Path(__file__).resolve().parents[3]
RAW = ROOT / "analysis/calibration/data/raw"
OUT = Path(__file__).resolve().parent


def series(code: str) -> dict[tuple[int, int], float]:
    path = RAW / f"fred_{code}.csv"
    with path.open(newline="", encoding="utf-8-sig") as f:
        reader = csv.DictReader(f)
        if reader.fieldnames != ["observation_date", code]:
            raise ValueError(f"unexpected header: {path}")
        result = {}
        for row in reader:
            if not row[code] or row[code] == ".":
                continue
            y, m, d = map(int, row["observation_date"].split("-"))
            if d != 1:
                raise ValueError(f"unexpected monthly date: {row}")
            result[y, m] = float(row[code])
        return result


def ar1_intercept(values: list[float]) -> tuple[float, float]:
    pairs = list(zip(values, values[1:]))
    xb = sum(x for x, _ in pairs) / len(pairs)
    yb = sum(y for _, y in pairs) / len(pairs)
    denom = sum((x - xb) ** 2 for x, _ in pairs)
    phi = sum((x - xb) * (y - yb) for x, y in pairs) / denom
    return phi, yb - phi * xb


def main() -> None:
    unrate = series("UNRATE")
    gpdi, gdp = series("GPDI"), series("GDP")
    windows = [("fit_1990Q1_2009Q4", 1990, 2009), ("holdout_2010Q1_2019Q4", 2010, 2019)]
    rows = []
    for name, first, last in windows:
        quarters = []
        investment_ratios = []
        for year in range(first, last + 1):
            for month in (1, 4, 7, 10):
                u = sum(unrate[year, month + offset] for offset in range(3)) / 3 / 100
                quarters.append(u)
                # BEA GPDI and GDP are both quarterly annual-rate dollar flows.
                # The existing calibration samples both at the first month of each quarter.
                investment_ratios.append(gpdi[year, month] / gdp[year, month])
        phi, intercept = ar1_intercept(quarters)
        rows.append({"window": name, "n_unemployment_quarters": len(quarters),
                     "n_ar1_pairs": len(quarters)-1, "unemployment_mean": sum(quarters)/len(quarters),
                     "unemployment_ar1_phi_with_intercept": phi, "unemployment_ar1_intercept": intercept,
                     "investment_gdp_mean": sum(investment_ratios)/len(investment_ratios),
                     "n_investment_quarters": len(investment_ratios)})
    with (OUT / "frozen_diagnostics.csv").open("w", newline="", encoding="utf-8") as f:
        w = csv.DictWriter(f, fieldnames=list(rows[0]))
        w.writeheader(); w.writerows(rows)
    with (OUT / "input_sha256.csv").open("w", newline="", encoding="utf-8") as f:
        w = csv.writer(f); w.writerow(["series", "sha256"])
        for path in sorted(RAW.glob("fred_*.csv")):
            w.writerow([path.stem.removeprefix("fred_"), hashlib.sha256(path.read_bytes()).hexdigest().upper()])
    print("wrote frozen_diagnostics.csv and input_sha256.csv")


if __name__ == "__main__":
    main()
