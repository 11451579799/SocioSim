"""Write compact reproducible strike-wedge tables from the captured paths."""

import argparse
import csv
from hashlib import file_digest
import json
from math import isfinite
from pathlib import Path
from statistics import fmean

from run import CASES


REPO = Path(__file__).resolve().parents[3]
SOURCE_COMMIT = "78cc1ceb0faa08d3a8ea5b7c015465dd1d606abe"
N_SECTORS = 12
KEY_TICKS = (1, 100, 500, 539, 550, 600, 675, 750, 1000, 5000, 16000, 20000)
LIMITS = ("productive_capacity", "temporary_derating", "demand", "floor", "tie")
METRICS = (
    "employment_rate", "unemployment", "real_gdp", "private_debt_gdp_annual", "report_wage_share",
    "labor_force", "admin_labor", "desired_productive_labor", "productive_labor_cap",
    "actual_productive_labor", "labor_scale", "strike_labor_loss", "applied_strike_labor_loss",
    "applied_workers_barred", "unused_productive_labor", "strike_unemployment_contribution",
    "unused_unemployment_contribution", "capacity_utilization", "grievance", "hardship",
    "grievance_threshold", "lagged_unemployment_for_politics", "lagged_inflation", "lagged_shortage",
    "shortage", "legitimacy_buffer", "elite_overproduction", "active_grievance_regions",
    "mean_regional_positive_excess", "fraction_response_ceiling", "social_stability",
    "policy_credibility", "total_closing_capital", "closing_cpi", "wage",
    "closing_inventory_value", "inventory_change_value",
    "closing_inventory_value_to_monthly_gdp",
)


def save(path, rows):
    with path.open("w", encoding="utf-8", newline="") as output:
        writer = csv.DictWriter(output, fieldnames=rows[0])
        writer.writeheader()
        writer.writerows(rows)


def ndjson(path):
    with path.open(encoding="utf-8") as stream:
        for line in stream:
            yield json.loads(line)


def metrics(row, dual):
    force = row["labor_force"]
    admin = row["admin_labor"]
    barred = (force - admin) * row["applied_strike_labor_loss"]
    idle = row["productive_labor_cap"] - row["actual_productive_labor"]
    identity = force - row["employed_labor"] - barred - idle
    threshold = row["grievance_threshold"]
    local_excess = [max(value - threshold, 0.0) for value in row["regional_grievance"]]
    return {
        **row,
        "employment_rate": 1.0 - row["unemployment"],
        "applied_workers_barred": barred,
        "unused_productive_labor": idle,
        "strike_unemployment_contribution": barred / force,
        "unused_unemployment_contribution": idle / force,
        "labor_identity_error": identity,
        "active_grievance_regions": sum(value > 0.0 for value in local_excess),
        "mean_regional_positive_excess": fmean(local_excess),
        "fraction_response_ceiling": row["strike_labor_loss"] / (0.02 if dual else 0.28),
        "closing_inventory_value_to_monthly_gdp": row["closing_inventory_value"] / row["nominal_gdp"],
    }


def drawdown(rows):
    # Match preset_suite_longrun.rs: update a strictly larger running peak,
    # then update drawdown only on a strictly greater drawdown.
    peak = None
    peak_to_trough = (0.0, None, None)
    for row in rows:
        if peak is None or row["real_gdp"] > peak["real_gdp"]:
            peak = row
        loss = ((peak["real_gdp"] - row["real_gdp"]) / peak["real_gdp"]
                if peak["real_gdp"] > 0.0 else 0.0)
        if loss > peak_to_trough[0]:
            peak_to_trough = loss, peak, row
    loss, peak, trough = peak_to_trough
    recovery = next((r["tick"] for r in rows[trough["tick"]:]
                     if r["real_gdp"] >= peak["real_gdp"]), "NA")
    return {
        "max_running_peak_drawdown_pct": loss * 100.0,
        "drawdown_peak_tick": peak["tick"],
        "drawdown_peak_real_gdp": peak["real_gdp"],
        "drawdown_trough_tick": trough["tick"],
        "drawdown_trough_real_gdp": trough["real_gdp"],
        "recovery_to_drawdown_peak_tick": recovery,
        "recovery_duration_ticks": recovery - trough["tick"] if recovery != "NA" else "NA",
    }


def gates(rows, late):
    early = rows[:4000]
    terminal = rows[-1000:]
    gdp_deviation = (fmean(r["real_gdp"] for r in late) / fmean(r["real_gdp"] for r in early) - 1) * 100
    u_change = (fmean(r["unemployment"] for r in late) - fmean(r["unemployment"] for r in early)) * 100
    wage_min = min(r["report_wage_share"] for r in terminal)
    employment_min = min(r["employment_rate"] for r in terminal)
    debt_positive = sum(r["private_debt_raw"] > 0 for r in terminal)
    strict = [abs(gdp_deviation) <= 10, abs(u_change) <= 5, wage_min > 0.01,
              employment_min > 0.05, debt_positive == len(terminal)]
    gdp_finite = all(isfinite(r["real_gdp"]) and r["real_gdp"] > 0 for r in rows)
    capital_finite = all(isfinite(r["total_closing_capital"]) and r["total_closing_capital"] > 0
                         for r in rows)
    terminal_finite = all(isfinite(r[key]) for key in
                          ("report_wage_share", "employment_rate", "private_debt_gdp_annual")
                          for r in terminal)
    terminal_pass = capital_finite and terminal_finite and all(strict[2:])
    return {
        "early20_to_late20_gdp_deviation_pct": gdp_deviation,
        "early20_to_late20_unemployment_change_pp": u_change,
        "terminal1000_wage_share_min": wage_min,
        "terminal1000_employment_rate_min": employment_min,
        "terminal1000_private_debt_positive_ticks": debt_positive,
        "strict_gdp_band": strict[0],
        "strict_unemployment_band": strict[1],
        "strict_terminal_wage_share": strict[2],
        "strict_terminal_employment": strict[3],
        "strict_terminal_debt": strict[4],
        "suite_gate_gdp_finite_positive": gdp_finite,
        "suite_gate_terminal_nonabsorbing": terminal_pass,
        "suite_gate_regression_band": all(strict[:2]),
        "suite_gate_overall": gdp_finite and terminal_pass and all(strict[:2]),
    }


def binding_stats(prefix, rows):
    counts = {f"first_{name}": sum(row[f"first_{name}"] for row in rows) for name in LIMITS}
    assert sum(counts.values()) == len(rows) * N_SECTORS
    return {
        **prefix,
        "start_tick": rows[0]["tick"],
        "end_tick": rows[-1]["tick"],
        "ticks": len(rows),
        "sector_months": len(rows) * N_SECTORS,
        **counts,
        "labor_cap_ticks": sum(row["labor_scale"] < 1.0 for row in rows),
        "unemployment_below_10pct_ticks": sum(row["unemployment"] < 0.10 for row in rows),
        "pre_cap_floor_raises_sector_months": sum(row["floor_raises_blended"] for row in rows),
        "post_cap_floor_raises_sector_months": sum(row["floor_raises_plan"] for row in rows),
        "any_pre_cap_floor_raise_ticks": sum(row["floor_raises_blended"] > 0 for row in rows),
        "any_post_cap_floor_raise_ticks": sum(row["floor_raises_plan"] > 0 for row in rows),
    }


def summarize(raw, evidence):
    summaries, key_ticks, bindings, trajectories, archives = [], [], [], [], []
    for preset, scenario in CASES:
        stem = f"{preset}_{scenario}"
        with (raw / f"{stem}.csv").open(encoding="utf-8", newline="") as stream:
            proof, = csv.DictReader(stream)
        assert proof["preset"] == preset and proof["scenario"] == scenario
        rows = [metrics(row, scenario == "low_strike_utilization_plan")
                for row in ndjson(raw / f"{stem}_macro.ndjson")]
        assert [r["tick"] for r in rows] == list(range(1, 20001))
        assert all(type(row["sfc_residual_raw"]) is int and row["sfc_residual_raw"] == 0 for row in rows)
        assert int(proof["max_abs_sfc_residual_raw"]) == 0
        assert int(proof["sfc_checks"]) == len(rows)
        late = rows[16000:]
        late_sector_count = 0
        for sector_row in ndjson(raw / f"{stem}.ndjson"):
            late_sector_count += 1
            macro_row = late[late_sector_count - 1]
            assert sector_row["tick"] == macro_row["tick"]
            assert len(sector_row["sectors"]) == N_SECTORS
            for name in LIMITS:
                assert sum(s["first_limit"] == name for s in sector_row["sectors"]) == macro_row[f"first_{name}"]
        assert late_sector_count == len(late)
        if scenario == "strike_off":
            assert all(row["applied_strike_labor_loss"] == 0 for row in rows)
        else:
            assert all(row["applied_strike_labor_loss"] == row["strike_labor_loss"] for row in rows)
        identity_error = max(abs(row["labor_identity_error"]) for row in rows)
        assert identity_error < 1e-10
        drawdown_stats = drawdown(rows)
        prefix = {"preset": preset, "scenario": scenario}
        trajectories.append({
            **proof,
            "source_commit": SOURCE_COMMIT,
            "max_abs_employment_identity_error_workers": identity_error,
            **drawdown_stats,
            **gates(rows, late),
        })
        for metric in METRICS:
            values = [row[metric] for row in late]
            summaries.append({**prefix, "start_tick": late[0]["tick"], "end_tick": late[-1]["tick"],
                              "ticks": len(late), "metric": metric, "mean": fmean(values),
                              "min": min(values), "max": max(values), "endpoint": values[-1]})
        selected = sorted(set(KEY_TICKS) | {drawdown_stats["drawdown_peak_tick"],
                                            drawdown_stats["drawdown_trough_tick"]})
        for tick in selected:
            row = rows[tick - 1]
            key_ticks.append({**prefix, "tick": tick, **{key: row[key] for key in METRICS},
                              **{f"first_{name}": row[f"first_{name}"] for name in LIMITS},
                              "floor_raises_blended": row["floor_raises_blended"],
                              "floor_raises_plan": row["floor_raises_plan"]})
        bindings += [binding_stats(prefix, rows), binding_stats(prefix, late)]
        for filename, note, count in (
            (f"{stem}_macro.ndjson", "macro row per tick, 1-20000", len(rows)),
            (f"{stem}.ndjson", "macro + 12 sector observations per tick, 16001-20000", len(late)),
        ):
            path = raw / filename
            with path.open("rb") as tape:
                digest = file_digest(tape, "sha256").hexdigest()
            archives.append({**prefix, "path": path.relative_to(REPO).as_posix(),
                             "bytes": path.stat().st_size, "sha256": digest, "rows": count,
                             "scope": note})
    for filename, rows in (
        ("summary.csv", summaries), ("key_ticks.csv", key_ticks), ("binding_counts.csv", bindings),
        ("trajectory_audit.csv", trajectories), ("raw_archive_index.csv", archives),
    ):
        save(evidence / filename, rows)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw", type=Path)
    parser.add_argument("evidence", type=Path)
    args = parser.parse_args()
    summarize(args.raw.resolve(), args.evidence.resolve())
