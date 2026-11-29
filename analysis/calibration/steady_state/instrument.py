"""Install the diagnostic hook only in an ignored, isolated 10b5ebe source tree."""

import argparse
from pathlib import Path
from shutil import copyfile


HERE = Path(__file__).resolve().parent
REPO = HERE.parents[2]


def install(root):
    scratch = REPO / "target" / "steady_state_probe_source"
    if root.resolve() != scratch.resolve():
        raise SystemExit(f"The probe source must be the isolated tree {scratch}")

    crate = root / "crates" / "sim-core"
    engine = crate / "src" / "engine.rs"
    source = engine.read_text(encoding="utf-8")

    def replace(old, new):
        nonlocal source
        if source.count(old) != 1:
            raise SystemExit(f"Expected exactly one 10b5ebe anchor: {old}")
        source = source.replace(old, new)

    replace(
        "use crate::sectors::{KlemsTechnology, NUM_SECTORS, SectorId, TechStepMetrics};",
        """use crate::sectors::{KlemsTechnology, NUM_SECTORS, SectorId, TechStepMetrics};
mod steady_state_observe;
use steady_state_observe::{SectorObservation, TickObservation};""",
    )
    replace(
        "    pub fn step(&mut self, mut next_policy: PolicyPrimitives) -> Result<TickReport, LedgerError> {",
        """    pub fn step(&mut self, next_policy: PolicyPrimitives) -> Result<TickReport, LedgerError> {
        self.step_with_steady_state_probe(next_policy, 1.0, None)
    }

    pub fn step_with_steady_state_probe(
        &mut self,
        mut next_policy: PolicyPrimitives,
        labor_factor: f64,
        observation: Option<&mut dyn std::io::Write>,
    ) -> Result<TickReport, LedgerError> {
        let mut sector_observations = observation.as_ref().map(|_| [SectorObservation::default(); NUM_SECTORS]);
        let opening_inventories = self.state.inventories;
        let opening_cpi = self.state.cpi;""",
    )
    replace(
        """            if embargo_i > 0.0 && s != SectorId::FossilEnergy as usize {""",
        """            let upstream_multiplier = sec_bottleneck;
            if embargo_i > 0.0 && s != SectorId::FossilEnergy as usize {""",
    )
    replace(
        "            let base_labor = planned_output[s] * self.state.tech.direct_labor[s] / effort_mult;",
        """            let direct_labor = self.state.tech.direct_labor[s];
            let base_labor = if labor_factor == 1.0 {
                planned_output[s] * direct_labor / effort_mult
            } else {
                planned_output[s] * (direct_labor * labor_factor) / effort_mult
            };""",
    )
    replace(
        "        }\n        let supply_chain_bottleneck = bottleneck_sum / NUM_SECTORS as f64;",
        """            if let Some(sectors) = &mut sector_observations {
                sectors[s] = SectorObservation {
                    market_target,
                    quota_target,
                    rationing_weight: rho,
                    blended,
                    cap_ceiling,
                    productive_capacity: productive_capacity[s],
                    upstream_multiplier,
                    adjusted_bottleneck: sec_bottleneck,
                    shock_multiplier: shock_sector_mult,
                    planned_output: planned_output[s],
                    direct_labor,
                    desired_labor: desired_labor[s],
                    ..SectorObservation::default()
                };
            }
        }
        let supply_chain_bottleneck = bottleneck_sum / NUM_SECTORS as f64;""",
    )
    replace(
        "            total_firm_wages += paid;",
        """            total_firm_wages += paid;
            if let Some(sectors) = &mut sector_observations {
                sectors[s].firm_wages_paid_raw = paid.raw();
            }""",
    )
    replace(
        "            let spend_g = gov_per_sector + government_consumption.mul_rate(operating_weight);",
        """            let operating_order = government_consumption.mul_rate(operating_weight);
            let spend_g = gov_per_sector + operating_order;""",
    )
    replace(
        "            let paid_g = spend_g.mul_rate(fill);",
        """            let paid_g = spend_g.mul_rate(fill);
            if let Some(sectors) = &mut sector_observations {
                let sector = &mut sectors[s];
                sector.high_order_raw = spend_h.raw();
                sector.low_order_raw = spend_l.raw();
                sector.operating_order_raw = operating_order.raw();
                sector.public_capital_order_raw = gov_per_sector.raw();
                sector.high_paid_raw = paid_h.raw();
                sector.low_paid_raw = paid_l.raw();
                sector.government_paid_raw = paid_g.raw();
                sector.government_operating_attributed_raw = operating_order.mul_rate(fill).min(paid_g).raw();
                sector.export_delivery_value = export_demand[s] * fill * transaction_prices[s];
            }""",
    )
    replace(
        "                input_expenses[user] += material * price;",
        """                input_expenses[user] += material * price;
                if let Some(sectors) = &mut sector_observations {
                    sectors[supplier].replacement_value += replacement * price;
                }""",
    )
    replace(
        "        Ok(TickReport {",
        """        if let Some(writer) = observation {
            let mut sectors = sector_observations.expect("observer has sector data");
            for s in 0..NUM_SECTORS {
                let sector = &mut sectors[s];
                sector.actual_labor = actual_labor[s];
                sector.output = realized_output[s];
                sector.transaction_price = transaction_prices[s];
                sector.input_fill = input_fill[s];
                sector.input_expense = input_expenses[s];
                sector.inventory_change_value =
                    (self.state.inventories[s] - opening_inventories[s]) * transaction_prices[s];
                sector.wage_bill_raw = wage_bills[s].raw();
            }
            let row = TickObservation {
                tick: next_tick,
                nominal_gdp,
                real_gdp,
                gross_output,
                intermediate_consumption,
                opening_cpi,
                closing_cpi: self.state.cpi,
                wage: self.state.nominal_wage,
                effort: effort_mult,
                systemic_efficiency: sys_eff,
                labor_factor,
                labor_force: self.state.total_labor_force,
                productive_labor_cap,
                labor_scale,
                admin_labor: self.state.total_labor_force * admin_labor_share,
                strike_labor_loss: politics.strike_labor_loss,
                employed_labor: self.state.employed_labor,
                unemployment: unemployment_rate,
                capacity_utilization: capacity_utilization_total / NUM_SECTORS as f64,
                report_wage_share: marxian.wage_share,
                configured_markup: physics.cost_markup,
                high_mpc: mpc_high,
                low_mpc: mpc_low,
                thrift_drag,
                welfare_raw: welfare_bill.raw(),
                admin_pay_raw: admin_wages.raw(),
                reform_raw: reform_bill.raw(),
                telemetry_raw: telemetry_bill.raw(),
                goods_exports_raw: exports.raw(),
                goods_imports_raw: imports.raw(),
                capital_gross_real: gross_investment_total,
                capital_opening: capital_base_total,
                capital_depreciation_real: depreciation_total,
                capital_net_real: net_investment_total,
                private_debt_raw: self.state.ledger.total_loans().raw(),
                public_debt_raw: self.state.ledger.gov_bonds_liab.raw(),
                sfc_residual_raw: self.state.ledger.net_financial_assets_raw()?,
                sectors,
            };
            serde_json::to_writer(&mut *writer, &row).expect("write steady-state observation");
            writer.write_all(b"\\n").expect("terminate steady-state observation");
        }
        Ok(TickReport {""",
    )
    source = source.replace("mod steady_state_observe;", '#[path = "steady_state_observe.rs"]\nmod steady_state_observe;')
    copyfile(HERE / "steady_state_observe.rs", crate / "src" / "steady_state_observe.rs")
    copyfile(HERE / "steady_state_probe.rs", crate / "examples" / "steady_state_probe.rs")
    engine.write_text(source, encoding="utf-8", newline="\n")


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source_root", type=Path)
    install(parser.parse_args().source_root)
