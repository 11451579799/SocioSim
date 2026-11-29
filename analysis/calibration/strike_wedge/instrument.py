"""Install diagnostic code only in a fresh 78cc1ce git archive under target."""

import argparse
from pathlib import Path
from shutil import copyfile
import subprocess


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]
SOURCE_COMMIT = "78cc1ceb0faa08d3a8ea5b7c015465dd1d606abe"


def original(root, path):
    candidate = root / path
    expected = subprocess.check_output(["git", "show", f"{SOURCE_COMMIT}:{path}"], cwd=REPO)
    observed = candidate.read_bytes()
    if observed != expected:
        raise SystemExit(f"Archive file differs from {SOURCE_COMMIT}: {path}")
    return observed.decode("utf-8")


def patch(source, replacements):
    for old, new in replacements:
        if source.count(old) != 1:
            raise SystemExit(f"Expected exactly one injection point: {old}")
        source = source.replace(old, new, 1)
    return source


def install(root):
    root = root.resolve()
    if root.parent != (REPO / "target").resolve() or not root.name.startswith("strike_wedge_source"):
        raise SystemExit("The archive must be in target/strike_wedge_source*.")
    engine_file = "crates/sim-core/src/engine.rs"
    politics_file = "crates/sim-core/src/politics.rs"
    engine = patch(original(root, engine_file), ENGINE_PATCH)
    politics = patch(original(root, politics_file), POLITICS_PATCH)
    (root / engine_file).write_text(engine, encoding="utf-8", newline="\n")
    (root / politics_file).write_text(politics, encoding="utf-8", newline="\n")
    copyfile(HERE / "observe.rs", root / "crates/sim-core/src/strike_wedge_observe.rs")
    copyfile(HERE / "probe.rs", root / "crates/sim-core/examples/strike_wedge_probe.rs")


POLITICS_PATCH = (
    (
        "        self.step_internal(input, None)",
        "        self.step_internal(input, None, false)",
    ),
    (
        "        diffusion: f64,\n    ) -> PoliticsMetrics {",
        "        diffusion: f64,\n        low_strike_response: bool,\n    ) -> PoliticsMetrics {",
    ),
    (
        "                diffusion,\n            )),\n        )",
        "                diffusion,\n            )),\n            low_strike_response,\n        )",
    ),
    (
        "        world: Option<(&SpatialEconomyGraph, [f64; 5], f64)>,",
        """        world: Option<(&SpatialEconomyGraph, [f64; 5], f64)>,
        low_strike_response: bool,""",
    ),
    (
        "            0.28 * (1.0 - (-2.4 * net_rebellion).exp())",
        """            if low_strike_response {
                0.02 * (1.0 - (-std::f64::consts::LN_2 * net_rebellion / 0.50).exp())
            } else {
                0.28 * (1.0 - (-2.4 * net_rebellion).exp())
            }""",
    ),
)


ENGINE_PATCH = (
    (
        "use crate::sectors::{KlemsTechnology, NUM_SECTORS, SectorId, TechStepMetrics};",
        """use crate::sectors::{KlemsTechnology, NUM_SECTORS, SectorId, TechStepMetrics};
#[path = "strike_wedge_observe.rs"]
mod strike_wedge_observe;
use strike_wedge_observe::{SectorObservation, SectorTape, TickObservation};""",
    ),
    (
        "    pub fn step(&mut self, mut next_policy: PolicyPrimitives) -> Result<TickReport, LedgerError> {",
        """    pub fn step(&mut self, next_policy: PolicyPrimitives) -> Result<TickReport, LedgerError> {
        self.step_with_strike_wedge_probe(next_policy, false, false, None, None)
    }

    pub fn step_with_strike_wedge_probe(
        &mut self,
        mut next_policy: PolicyPrimitives,
        remove_cap_wedge: bool,
        low_strike_and_utilization_plan: bool,
        macro_tape: Option<&mut dyn std::io::Write>,
        sector_tape: Option<&mut dyn std::io::Write>,
    ) -> Result<TickReport, LedgerError> {
        let mut observations = [SectorObservation::default(); NUM_SECTORS];
        let observe = macro_tape.is_some();
        let opening_cpi = self.state.cpi;""",
    ),
    (
        "        let politics = self.state.politics.step_with_world(",
        """        let lagged_shortage = self.state.prev_shortage_ratio;
        let politics = self.state.politics.step_with_world(""",
    ),
    (
        "            physics.grievance_diffusion,\n        );",
        """            physics.grievance_diffusion,
            low_strike_and_utilization_plan,
        );
        let regional_grievance = self.state.politics.regional_grievance;
        let hardship = 1.6 * prev_unemployment + 2.2 * prev_inflation.abs() + 2.5 * lagged_shortage;
        let legitimacy_buffer = 0.45 * self.state.policy.welfare_transfer_share
            + 0.20 * self.state.policy.workplace_democracy
            + 0.12 * politics.policy_credibility;
        let deterrence = 0.25 * self.state.policy.audit_probability
            + 0.20 * self.state.policy.centralization_degree;""",
    ),
    (
        "        let productive_labor_cap = self.state.total_labor_force",
        """        let applied_strike_labor_loss = if remove_cap_wedge {
            0.0
        } else {
            politics.strike_labor_loss
        };
        let productive_labor_cap = self.state.total_labor_force""",
    ),
    (
        "            * (1.0 - politics.strike_labor_loss);",
        "            * (1.0 - applied_strike_labor_loss);",
    ),
    (
        "            if embargo_i > 0.0 && s != SectorId::FossilEnergy as usize {",
        """            let upstream_multiplier = sec_bottleneck;
            if embargo_i > 0.0 && s != SectorId::FossilEnergy as usize {""",
    ),
    (
        "            let available_imports = import_supply_ratio * self.state.import_financing_fill[s];",
        """            let embargo_multiplier = if upstream_multiplier > 0.0 {
                sec_bottleneck / upstream_multiplier
            } else {
                1.0
            };
            let available_imports = import_supply_ratio * self.state.import_financing_fill[s];""",
    ),
    (
        "            planned_output[s] = blended.min(cap_ceiling).max(1.0);",
        """            let stock_blended = blended;
            let blended = if low_strike_and_utilization_plan {
                blended.max(physics.normal_capacity_utilization * productive_capacity[s])
            } else {
                blended
            };
            planned_output[s] = blended.min(cap_ceiling).max(1.0);""",
    ),
    (
        "        }\n        let supply_chain_bottleneck = bottleneck_sum / NUM_SECTORS as f64;",
        """            if observe {
                observations[s] = SectorObservation {
                    opening_demand: self.state.demand[s],
                    opening_output: self.state.outputs[s],
                    opening_inventory: self.state.inventories[s],
                    market_target,
                    quota_target,
                    rationing_weight: rho,
                    stock_blended,
                    blended,
                    cap_ceiling,
                    productive_capacity: productive_capacity[s],
                    upstream_multiplier,
                    embargo_multiplier,
                    adjusted_bottleneck: sec_bottleneck,
                    shock_multiplier: shock_sector_mult,
                    import_exposure: import_exposure[s],
                    import_share: trade.import_share[s],
                    import_financing_open: self.state.import_financing_fill[s],
                    planned_output: planned_output[s],
                    direct_labor: self.state.tech.direct_labor[s],
                    desired_labor: desired_labor[s],
                    first_limit: SectorObservation::classify(blended, cap_ceiling, productive_capacity[s]),
                    floor_raises_blended: blended > stock_blended,
                    floor_raises_plan: planned_output[s] > stock_blended.min(cap_ceiling).max(1.0),
                    ..SectorObservation::default()
                };
            }
        }
        let supply_chain_bottleneck = bottleneck_sum / NUM_SECTORS as f64;""",
    ),
    (
        "            total_firm_wages += paid;",
        """            total_firm_wages += paid;
            observations[s].firm_wages_paid_raw = paid.raw();""",
    ),
    (
        "            let spend_g = gov_per_sector + government_consumption.mul_rate(operating_weight);",
        """            let operating_order = government_consumption.mul_rate(operating_weight);
            let spend_g = gov_per_sector + operating_order;""",
    ),
    (
        "            exports += self.state.ledger.settle_trade(",
        "            let paid_export = self.state.ledger.settle_trade(",
    ),
    (
        "            let vat = (paid_h + paid_l)",
        """            exports += paid_export;
            if observe {
                let sector = &mut observations[s];
                sector.goods_available = available;
                sector.interfirm_order = interfirm_demand[s];
                sector.export_order = export_demand[s];
                sector.order_qty = total_s_demand;
                sector.sold_qty = sold;
                sector.high_order_raw = spend_h.raw();
                sector.low_order_raw = spend_l.raw();
                sector.operating_order_raw = operating_order.raw();
                sector.public_capital_order_raw = gov_per_sector.raw();
                sector.high_paid_raw = paid_h.raw();
                sector.low_paid_raw = paid_l.raw();
                sector.government_paid_raw = paid_g.raw();
                sector.government_operating_attributed_raw = operating_order.mul_rate(fill).min(paid_g).raw();
                sector.export_paid_raw = paid_export.raw();
            }

            let vat = (paid_h + paid_l)""",
    ),
    (
        "                input_expenses[user] += material * price;",
        """                input_expenses[user] += material * price;
                observations[supplier].replacement_value += replacement * price;""",
    ),
    (
        "            imports += paid;",
        """            imports += paid;
            observations[user].import_paid_raw = paid.raw();""",
    ),
    (
        "        Ok(TickReport {",
        """        if let Some(writer) = macro_tape {
            for (s, sector) in observations.iter_mut().enumerate() {
                sector.actual_labor = actual_labor[s];
                sector.output = realized_output[s];
                sector.transaction_price = transaction_prices[s];
                sector.closing_price = self.state.prices[s];
                sector.input_fill = input_fill[s];
                sector.input_expense = input_expenses[s];
                sector.closing_inventory = self.state.inventories[s];
                sector.inventory_change_value =
                    (sector.closing_inventory - sector.opening_inventory) * transaction_prices[s];
                sector.wage_bill_raw = wage_bills[s].raw();
                sector.product_tax_raw = product_taxes[s].raw();
                sector.import_order_raw = import_orders[s].raw();
                sector.import_financing_close = self.state.import_financing_fill[s];
            }
            let first = |name| observations.iter().filter(|s| s.first_limit == name).count();
            let row = TickObservation {
                tick: next_tick,
                nominal_gdp,
                real_gdp,
                opening_cpi,
                closing_cpi: self.state.cpi,
                wage: self.state.nominal_wage,
                effort: effort_mult,
                systemic_efficiency: sys_eff,
                labor_force: self.state.total_labor_force,
                productive_labor_cap,
                desired_productive_labor: total_desired,
                actual_productive_labor: actual_labor.iter().sum(),
                labor_scale,
                admin_labor: self.state.total_labor_force * admin_labor_share,
                strike_labor_loss: politics.strike_labor_loss,
                applied_strike_labor_loss,
                employed_labor: self.state.employed_labor,
                unemployment: unemployment_rate,
                grievance: politics.grievance,
                hardship,
                deterrence,
                grievance_threshold: 0.32 + deterrence - 0.10 * politics.elite_overproduction,
                lagged_unemployment_for_politics: prev_unemployment,
                lagged_inflation: prev_inflation,
                lagged_shortage,
                shortage: shortage_ratio,
                legitimacy_buffer,
                elite_overproduction: politics.elite_overproduction,
                regional_grievance,
                social_stability: politics.social_stability_index,
                policy_credibility: politics.policy_credibility,
                capacity_utilization: capacity_utilization_total / NUM_SECTORS as f64,
                report_wage_share: marxian.wage_share,
                configured_markup: physics.cost_markup,
                high_mpc: mpc_high,
                low_mpc: mpc_low,
                thrift_drag,
                welfare_raw: welfare_bill.raw(),
                admin_pay_raw: admin_wages.raw(),
                goods_exports_raw: exports.raw(),
                goods_imports_raw: imports.raw(),
                private_debt_gdp_annual: self.state.ledger.total_loans().to_f64()
                    / (nominal_gdp * 12.0).max(1.0),
                private_debt_raw: self.state.ledger.total_loans().raw(),
                public_debt_raw: self.state.ledger.gov_bonds_liab.raw(),
                sfc_residual_raw: self.state.ledger.net_financial_assets_raw()?,
                import_supply_ratio,
                meso_capacity_multiplier,
                market_transaction_drag: costs.market_transaction_drag,
                first_productive_capacity: first("productive_capacity"),
                first_temporary_derating: first("temporary_derating"),
                first_demand: first("demand"),
                first_floor: first("floor"),
                first_tie: first("tie"),
                floor_raises_blended: observations.iter().filter(|s| s.floor_raises_blended).count(),
                floor_raises_plan: observations.iter().filter(|s| s.floor_raises_plan).count(),
                opening_inventory_value: observations.iter().map(|s| s.opening_inventory * s.transaction_price).sum(),
                closing_inventory_value: observations.iter().map(|s| s.closing_inventory * s.transaction_price).sum(),
                inventory_change_value: observations.iter().map(|s| s.inventory_change_value).sum(),
                total_closing_capital: self.state.ledger.firm_capital_stock.iter().sum(),
            };
            serde_json::to_writer(&mut *writer, &row).expect("write macro observation");
            writer.write_all(b"\\n").expect("write macro newline");
            if let Some(writer) = sector_tape {
                let tape = SectorTape { tick: &row, sectors: &observations };
                serde_json::to_writer(&mut *writer, &tape).expect("write sector observation");
                writer.write_all(b"\\n").expect("write sector newline");
            }
        }
        Ok(TickReport {""",
    ),
)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source_root", type=Path)
    install(parser.parse_args().source_root)
