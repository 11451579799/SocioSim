"""Validate the terminal tape and reproduce the macro and sector CSVs."""

import argparse
import csv
from hashlib import file_digest
import json
from math import fsum, isclose
from pathlib import Path
from statistics import mean

from run_probe import PRESETS, SCENARIOS


HERE = Path(__file__).resolve().parent
V7 = HERE.parents[1] / "preset_impl" / "wage_task2" / "v7" / "suite_20k_v7.csv"
FIRST_PASS = HERE / "terminal20_snapshot" / "summary.csv"
SCALE = 1_000_000
FIRST_TICK = 16_001
LAST_TICK = 20_000
TAPE_INTERVAL = 200
SECTORS = (
    "Agriculture", "FossilEnergy", "CleanPower", "MiningMetallurgy", "HeavyMachinery",
    "Chemicals", "ConsumerMfg", "Construction", "Logistics", "InfoCompute", "PublicServices",
    "CommerceFinance",
)
SECTOR_MEANS = (
    "market_target", "quota_target", "rationing_weight", "blended", "cap_ceiling",
    "productive_capacity", "upstream_multiplier", "adjusted_bottleneck", "shock_multiplier",
    "planned_output", "direct_labor", "effective_direct_labor", "effort", "labor_scale",
    "desired_labor", "actual_labor", "labor_equation_residual", "desired_labor_lost_to_ceiling",
    "output", "transaction_price", "input_fill", "utilization", "unit_labor_cost", "markup_proxy",
)
BINDINGS = ("demand", "productive_capacity", "temporary_derating", "floor", "tie")


def sum_field(rows, field):
    return sum(row[field] for row in rows)


def mean_fields(rows, fields):
    return {field: mean(row[field] for row in rows) for field in fields}


def close(left, right):
    assert isclose(left, right, rel_tol=0.0, abs_tol=1e-10), (left, right)


def sector_metrics(row, sector):
    blended, ceiling = sector["blended"], sector["cap_ceiling"]
    planned, output = sector["planned_output"], sector["output"]
    direct = sector["direct_labor"] * row["labor_factor"]
    effort, scale = row["effort"], row["labor_scale"]
    expected_labor = planned * direct / effort
    close(planned, max(1.0, min(blended, ceiling)))
    close(output, max(0.5, planned * scale))
    close(sector["desired_labor"], expected_labor)
    close(sector["actual_labor"], expected_labor * scale)
    if min(blended, ceiling) < 1.0:
        binding = "floor"
    elif blended < ceiling:
        binding = "demand"
    elif ceiling < blended:
        binding = ("productive_capacity" if sector["productive_capacity"] <= blended
                   else "temporary_derating")
    else:
        binding = "tie"

    unit_labor_cost = sector["wage_bill_raw"] / SCALE / output
    unit_cost = unit_labor_cost + sector["input_expense"] / output
    return {
        **sector, "effective_direct_labor": direct, "effort": effort, "labor_scale": scale,
        "labor_equation_residual": sector["desired_labor"] - expected_labor,
        "desired_labor_lost_to_ceiling": max(0.0, blended - planned) * direct / effort,
        "utilization": min(1.5, output / sector["productive_capacity"]),
        "unit_labor_cost": unit_labor_cost,
        "markup_proxy": sector["transaction_price"] / unit_cost - 1.0 if unit_cost else None,
        "first_limit": binding,
    }


def tick_metrics(row, sectors):
    labor_force, scale = row["labor_force"], row["labor_scale"]
    desired = fsum(s["desired_labor"] for s in sectors)
    actual = fsum(s["actual_labor"] for s in sectors)
    potential = row["productive_labor_cap"]
    employed = actual + row["admin_labor"]
    close(scale, min(1.0, potential / desired))
    close(employed, row["employed_labor"])
    close(row["unemployment"], min(1.0, max(0.0, 1 - employed / labor_force)))
    close(row["capacity_utilization"], mean(s["utilization"] for s in sectors))
    close(row["gross_output"], fsum(s["output"] * s["transaction_price"] for s in sectors))
    close(row["intermediate_consumption"], fsum(s["input_expense"] for s in sectors))
    close(row["nominal_gdp"], row["gross_output"] - row["intermediate_consumption"])
    assert row["sfc_residual_raw"] == 0

    raw = {field: sum_field(sectors, field) for field in (
        "high_order_raw", "low_order_raw", "operating_order_raw", "public_capital_order_raw",
        "high_paid_raw", "low_paid_raw", "government_paid_raw", "government_operating_attributed_raw",
        "wage_bill_raw", "firm_wages_paid_raw",
    )}
    raw["public_capital_attributed_raw"] = raw["government_paid_raw"] - raw["government_operating_attributed_raw"]
    raw["household_paid_raw"] = raw["high_paid_raw"] + raw["low_paid_raw"]
    raw["wages_paid_raw"] = raw["firm_wages_paid_raw"] + row["admin_pay_raw"]
    raw["compensation_bill_raw"] = raw["wage_bill_raw"] + row["admin_pay_raw"]
    raw["net_goods_exports_raw"] = row["goods_exports_raw"] - row["goods_imports_raw"]
    replacement = fsum(s["replacement_value"] for s in sectors)
    inventory = fsum(s["inventory_change_value"] for s in sectors)
    export_delivered = fsum(s["export_delivery_value"] for s in sectors)
    export_settlement_gap = export_delivered - row["goods_exports_raw"] / SCALE
    gdp = row["nominal_gdp"]
    covered_final_uses = (
        (raw["household_paid_raw"] + raw["government_paid_raw"] + raw["net_goods_exports_raw"]) / SCALE
        + replacement + inventory
    )
    residual = gdp - covered_final_uses
    # Household/government settlement rounds the combined per-sector amounts to Money.
    assert abs(residual - export_settlement_gap) <= 3 * len(SECTORS) / SCALE
    lost_labor = fsum(s["desired_labor_lost_to_ceiling"] for s in sectors)
    planned = fsum(s["planned_output"] for s in sectors)
    implied_with_no_ceilings = min(desired + lost_labor, potential) + row["admin_labor"]
    implied_with_no_strikes = min(desired, labor_force - row["admin_labor"]) + row["admin_labor"]
    return {
        **row, **raw,
        "wage_to_closing_cpi": row["wage"] / row["closing_cpi"],
        "wage_to_opening_cpi": row["wage"] / row["opening_cpi"],
        "unit_labor_cost": raw["wage_bill_raw"] / SCALE / fsum(s["output"] for s in sectors),
        "paid_wage_share": raw["wages_paid_raw"] / SCALE / gdp,
        "private_debt_to_annual_gdp": row["private_debt_raw"] / SCALE / (12 * gdp),
        "public_debt_to_annual_gdp": row["public_debt_raw"] / SCALE / (12 * gdp),
        "delivered_private_replacement_value": replacement,
        "inventory_change_value": inventory,
        "export_delivery_value": export_delivered,
        "export_settlement_gap": export_settlement_gap,
        "capital_gross_opening_cpi_proxy": row["capital_gross_real"] * row["opening_cpi"],
        "capital_gross_over_opening_capital": row["capital_gross_real"] / row["capital_opening"],
        "covered_final_uses": covered_final_uses,
        "gdp_expenditure_residual": residual,
        "gdp_residual_after_export_gap": residual - export_settlement_gap,
        "planned_output": planned,
        "productive_capacity": fsum(s["productive_capacity"] for s in sectors),
        "cap_ceiling": fsum(s["cap_ceiling"] for s in sectors),
        "planned_output_weighted_direct_labor": fsum(s["planned_output"] * s["direct_labor"] for s in sectors) / planned,
        "desired_labor": desired,
        "actual_labor": actual,
        "desired_labor_lost_to_ceiling": lost_labor,
        "employment_arithmetic_residual": row["employed_labor"] - employed,
        "labor_equation_residual": fsum(s["labor_equation_residual"] for s in sectors),
        "unused_productive_labor": potential - actual,
        "productive_labor_blocked_by_strikes": labor_force - potential - row["admin_labor"],
        "unemployment_at_current_targets_without_ceilings": 1.0 - implied_with_no_ceilings / labor_force,
        "unemployment_at_observed_plans_without_strike_loss": 1.0 - implied_with_no_strikes / labor_force,
        **{f"{binding}_sector_count": sum(s["first_limit"] == binding for s in sectors) for binding in BINDINGS},
        "sectors_under_labor_scaling": len(sectors) if scale < 1.0 else 0,
    }


def macro_summary(proof, ticks):
    selected = {key: mean(row[key] for row in ticks) for key in ticks[0] if key not in ("tick", "sectors")}
    selected["labor_scale_below_one_ticks"] = sum(row["labor_scale"] < 1.0 for row in ticks)
    selected["unemployment_min"] = min(row["unemployment"] for row in ticks)
    selected["unemployment_max"] = max(row["unemployment"] for row in ticks)
    selected["unemployment_tick_20000"] = ticks[-1]["unemployment"]
    selected["terminal_ticks_below_10pct"] = sum(row["unemployment"] < 0.1 for row in ticks)
    selected["max_abs_employment_arithmetic_residual"] = max(abs(row["employment_arithmetic_residual"]) for row in ticks)
    selected["max_abs_labor_equation_residual"] = max(abs(row["labor_equation_residual"]) for row in ticks)
    selected["max_abs_gdp_residual_after_export_gap"] = max(abs(row["gdp_residual_after_export_gap"]) for row in ticks)
    selected["nominal_gdp_terminal_sum"] = denominator = fsum(row["nominal_gdp"] for row in ticks)
    monetary_fields = (
        "high_order_raw", "low_order_raw", "high_paid_raw", "low_paid_raw", "household_paid_raw",
        "government_paid_raw", "government_operating_attributed_raw", "public_capital_attributed_raw",
        "welfare_raw", "admin_pay_raw", "reform_raw", "telemetry_raw", "goods_exports_raw",
        "goods_imports_raw", "net_goods_exports_raw",
    )
    for field in monetary_fields:
        selected[field + "_terminal_sum"] = exact = sum_field(ticks, field)
        selected[field.removesuffix("_raw") + "_over_gdp"] = exact / SCALE / denominator
    for field in ("gross_output", "intermediate_consumption", "delivered_private_replacement_value",
                  "capital_gross_opening_cpi_proxy", "inventory_change_value", "gdp_expenditure_residual"):
        selected[field + "_over_gdp"] = fsum(row[field] for row in ticks) / denominator
    selected["gfcf_total_market_price"] = "NA"
    selected["elapsed_terminal_ticks"] = len(ticks)
    for binding in BINDINGS:
        selected[f"{binding}_sector_tick_count"] = sum_field(ticks, f"{binding}_sector_count")
    return {**proof, **selected}


def write_csv(path, rows):
    with path.open("w", newline="", encoding="utf-8") as file:
        writer = csv.DictWriter(file, fieldnames=list(rows[0]), lineterminator="\n")
        writer.writeheader()
        writer.writerows(rows)


def summarize(source, output):
    with V7.open(newline="", encoding="utf-8") as file:
        prior_v7 = {row["preset_id"]: row for row in csv.DictReader(file) if row["seed"] == "42"}
    with FIRST_PASS.open(newline="", encoding="utf-8") as file:
        first_pass_hashes = {(row["preset"], row["scenario"]): row["trajectory_fnv1a64"] for row in csv.DictReader(file)}
    macro_tape, sector_tape, macro_table, sector_table = [], [], [], []
    raw_index = []
    for preset in PRESETS:
        for scenario in SCENARIOS:
            prefix = f"{preset}_{scenario}"
            with (source / f"{prefix}.csv").open(newline="", encoding="utf-8") as file:
                proof, = list(csv.DictReader(file))
            assert [proof[key] for key in ("preset", "scenario", "seed", "ticks", "sfc_checks", "max_abs_sfc_residual_raw")] == [preset, scenario, "42", "20000", "20000", "0"]
            assert proof["trajectory_fnv1a64"] == first_pass_hashes[preset, scenario]
            if scenario == "baseline":
                assert proof["trajectory_fnv1a64"] == prior_v7[preset]["trajectory_fnv1a64"]
            case = {"preset": preset, "scenario": scenario}
            ticks = []
            by_sector = [[] for _ in SECTORS]
            raw_path = source / f"{prefix}.ndjson"
            with raw_path.open(encoding="utf-8") as file:
                for tick, line in zip(range(FIRST_TICK, LAST_TICK + 1), file, strict=True):
                    row = json.loads(line)
                    assert row["tick"] == tick and len(row["sectors"]) == len(SECTORS)
                    assert row["labor_factor"] == (1.5 if scenario == "labor_150" else 1.0)
                    sectors = [sector_metrics(row, sector) for sector in row.pop("sectors")]
                    metrics = tick_metrics(row, sectors)
                    ticks.append(metrics)
                    for name, records, sector in zip(SECTORS, by_sector, sectors, strict=True):
                        records.append(sector)
                        if tick % TAPE_INTERVAL == 0:
                            sector_tape.append({**case, "tick": tick, "sector": name, **sector})
                    if tick % TAPE_INTERVAL == 0:
                        macro_tape.append({**case, **metrics})
            with raw_path.open("rb") as file:
                raw_index.append({**case, "file": raw_path.name, "bytes": raw_path.stat().st_size,
                                  "sha256": file_digest(file, "sha256").hexdigest()})
            summary = macro_summary(proof, ticks)
            if scenario == "baseline":
                close(summary["unemployment"], float(prior_v7[preset]["late20_mean_unemployment"]))
                close(summary["real_gdp"], float(prior_v7[preset]["late20_mean_gdp"]))
            macro_table.append(summary)
            for name, records in zip(SECTORS, by_sector, strict=True):
                sector_table.append({
                    **case, "sector": name, **mean_fields(records, SECTOR_MEANS),
                    **{f"{binding}_ticks": sum(s["first_limit"] == binding for s in records) for binding in BINDINGS},
                    "labor_scaling_ticks": sum(s["labor_scale"] < 1.0 for s in records),
                })

    for name, records in (("macro_tape", macro_tape), ("sector_tape", sector_tape),
                          ("summary", macro_table), ("sector_summary", sector_table),
                          ("raw_archive_index", raw_index)):
        write_csv(output / f"{name}.csv", records)
    print("6 cases / 120,000 exact SFC tick checks / 6 matching first-pass hashes / 2 matching V7 baselines")
    print("Validated 24,000 terminal macro rows and 288,000 sector rows; exported every 200th tick as sample tape")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("raw_directory", type=Path)
    parser.add_argument("output_directory", type=Path)
    args = parser.parse_args()
    summarize(args.raw_directory, args.output_directory)
