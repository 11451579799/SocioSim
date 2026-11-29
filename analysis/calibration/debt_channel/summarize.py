"""Validate exact principal balances and emit compact Round 10 evidence."""

import argparse
import csv
import hashlib
from pathlib import Path
from statistics import mean


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
MONEY_SCALE = 1_000_000
TICKS = 20_000
WINDOW = 4_000
FLOWS = (
    "wage_gap_requested_raw", "wage_originations_raw", "desired_anchor_delta_raw",
    "extra_anchor_requested_raw", "extra_anchor_originations_raw", "other_originations_raw",
    "repayments_raw", "writeoffs_raw", "interest_accrued_raw", "interest_paid_raw",
    "interest_capitalized_raw", "firm_wage_bill_raw", "firm_wages_paid_raw", "admin_wages_raw",
)


def read(path):
    with path.open(newline="", encoding="utf-8") as stream:
        return list(csv.DictReader(stream))


def write(path, rows):
    with path.open("w", newline="", encoding="utf-8") as stream:
        writer = csv.DictWriter(stream, fieldnames=list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def loans_to_gdp(row, loans):
    return loans / MONEY_SCALE / row["annual_nominal_gdp_denominator"]


def principal_change(row):
    return (
        row["wage_originations_raw"] + row["extra_anchor_originations_raw"]
        + row["other_originations_raw"] + row["interest_capitalized_raw"]
        - row["repayments_raw"] - row["writeoffs_raw"]
    )


def attribution(raw, destination):
    tape = raw / "attribution_raw.csv"
    rows = [
        {name: (int(value) if name.endswith("_raw") or name == "tick" else float(value))
         for name, value in row.items()}
        for row in read(tape)
    ]
    assert len(rows) == TICKS
    for tick, row in enumerate(rows, 1):
        assert row["tick"] == tick
        closing = row["closing_loans_raw"]
        opening = row["opening_loans_raw"]
        assert closing == opening + principal_change(row)
        assert row["after_origination_loans_raw"] == (
            opening + row["wage_originations_raw"] + row["extra_anchor_originations_raw"]
            + row["other_originations_raw"]
        )
        assert row["loan_stock_residual_raw"] == row["sfc_residual_raw"] == 0
        if tick < TICKS:
            assert closing == rows[tick]["opening_loans_raw"]
        excess = closing - row["target_loans_raw"]
        row["closing_loans_minus_target_raw"] = excess
        row["closing_debt_gdp"] = loans_to_gdp(row, closing)
        row["target_loans_gdp"] = loans_to_gdp(row, row["target_loans_raw"])
        row["closing_excess_gdp"] = loans_to_gdp(row, excess)

    key_ticks = {1, 2, 10, 100, 500, 1000, 2000, 4000, 8000, 12000, 16000, 16001, 18000, 18001, 20000}
    for excess in (0.0, 0.01, 0.10, 1.0, 10.0):
        first = next(row["tick"] for row in rows if row["closing_excess_gdp"] > excess)
        key_ticks.update((first - 1, first))
    first_open_above = next(row["tick"] for row in rows if row["opening_loans_raw"] > row["target_loans_raw"])
    key_ticks.update((first_open_above - 1, first_open_above))
    write(destination / "attribution.csv", [row for row in rows if row["tick"] in key_ticks])

    periods = [(1, TICKS), (1, 1000), (1001, 4000), (4001, 8000), (8001, 12000),
               (12001, 16000), (16001, 18000), (18001, TICKS), (16001, TICKS)]
    rollups = []
    for start, end in periods:
        sample = rows[start - 1:end]
        first, last = sample[0], sample[-1]
        totals = {name: sum(row[name] for row in sample) for name in FLOWS}
        net = last["closing_loans_raw"] - first["opening_loans_raw"]
        assert net == principal_change(totals)
        rollups.append({
            "first_tick": start, "last_tick": end, "ticks": len(sample),
            "opening_loans_raw": first["opening_loans_raw"],
            "closing_loans_raw": last["closing_loans_raw"],
            "net_principal_change_raw": net,
            **totals,
            "interest_accrued_less_paid_raw": totals["interest_accrued_raw"] - totals["interest_paid_raw"],
            "opening_firm_deposits_raw": first["opening_firm_deposits_raw"],
            "closing_firm_deposits_raw": last["closing_firm_deposits_raw"],
            "firm_deposits_close_mean_raw": mean(row["closing_firm_deposits_raw"] for row in sample),
            "nominal_gdp_mean": mean(row["nominal_gdp"] for row in sample),
            "annual_nominal_gdp_denominator_mean": mean(row["annual_nominal_gdp_denominator"] for row in sample),
            "opening_nominal_capital_mean": mean(row["opening_nominal_capital"] for row in sample),
            "closing_debt_gdp_mean": mean(row["closing_debt_gdp"] for row in sample),
            "target_loans_gdp_mean": mean(row["target_loans_gdp"] for row in sample),
            "closing_excess_gdp_mean": mean(row["closing_excess_gdp"] for row in sample),
        })
    write(destination / "attribution_periods.csv", rollups)
    with tape.open("rb") as stream:
        sha = hashlib.file_digest(stream, "sha256").hexdigest()
    write(destination / "raw_archive_index.csv", [{
        "path": tape.relative_to(REPO).as_posix(),
        "bytes": tape.stat().st_size, "data_rows": len(rows), "sha256": sha,
    }])


def grid(raw, destination):
    rows = []
    for path in sorted(raw.glob("pre_*.csv")) + sorted(raw.glob("post_*.csv")):
        sample = read(path)
        assert len(sample) == 1
        row = sample[0]
        row.setdefault("firm_credit_to_gdp_limit", "0")
        rows.append(row)
    assert len(rows) == 17
    by_run = {(r["phase"], r["scenario"], r["seed"]): r for r in rows}
    assert len(by_run) == len(rows)
    for row in rows:
        assert int(row["ticks"]) == int(row["sfc_checks"]) == TICKS
        assert int(row["max_abs_sfc_residual_raw"]) == 0
    for seed in ("1", "42"):
        pre = by_run["pre", "default", seed]
        post = by_run["post", "default", seed]
        assert {k: v for k, v in pre.items() if k != "phase"} == {
            k: v for k, v in post.items() if k not in ("phase", "firm_credit_to_gdp_limit")
        } | {"firm_credit_to_gdp_limit": "0"}
    write(destination / "trajectory_audit.csv", rows)

    candidates = []
    for row in rows:
        if not row["scenario"].startswith("pilot_"):
            continue
        numbers = {key: float(value) for key, value in row.items()
                   if key.startswith(("debt_gdp_", "unemployment_mean_", "wage_share_mean_", "real_gdp_drawdown_"))}
        trend = numbers["debt_gdp_second_half_mean"] - numbers["debt_gdp_first_half_mean"]
        unemployment_pass = 3.5 <= numbers["unemployment_mean_pct"] <= 7.5
        wage_share_pass = 45.0 <= numbers["wage_share_mean_pct"] <= 65.0
        debt_mean_pass = 0.4 <= numbers["debt_gdp_mean"] <= 1.6
        debt_objective_pass = 0.6 <= numbers["debt_gdp_mean"] <= 1.5
        nonexplosive = numbers["debt_gdp_above_1_6_ticks"] == 0 and numbers["debt_gdp_final"] <= 1.6 and trend <= 0.10
        drawdown_pass = numbers["real_gdp_drawdown_pct"] < 40.0
        candidates.append({
            **row, "debt_gdp_late_half_increase": trend,
            "unemployment_pass": unemployment_pass, "wage_share_pass": wage_share_pass,
            "debt_mean_pass": debt_mean_pass, "debt_objective_pass": debt_objective_pass,
            "debt_nonexplosion_pass": nonexplosive, "drawdown_pass": drawdown_pass,
            "joint_pass": all((unemployment_pass, wage_share_pass, debt_mean_pass, nonexplosive, drawdown_pass)),
        })
    assert len(candidates) == 12
    write(destination / "grid.csv", candidates)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("--destination", type=Path, default=HERE)
    args = parser.parse_args()
    args.destination.mkdir(parents=True, exist_ok=True)
    attribution(args.raw.resolve(), args.destination)
    grid(args.raw.resolve(), args.destination)
