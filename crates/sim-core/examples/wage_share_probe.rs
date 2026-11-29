//! Diagnostic trace for wage-share and household-income dynamics.
//!
//! Usage: cargo run -p sim-core --example wage_share_probe -- <out.csv> <ticks> <preset|legacy> [seed]
//!
//! Every tick asserts exact i128 SFC and writes one compact row of the
//! quantities needed to separate nominal-wage collapse, price deflation,
//! output collapse and unpaid wage bills.

use sim_core::{AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, PresetSuite, SimulationEngine, WorldPhysics};
use sim_core::engine::HouseholdBasket;
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};
use std::path::PathBuf;

const HEADER: &str = "tick,wage,cpi,real_wage,labor_value_price_index,unemployment,employed,labor_force,wage_share,nominal_gdp,real_gdp,comp_accrued,comp_paid,hh_high,hh_low,invest_rate,capacity_util,loans,firm_deposits,gov_bonds,m1,car,shortage,price_min,price_mean,price_max,capital,profitable_share,firm_deposit_min,firm_deposit_neg,prev_infl,emp_gap,phillips_growth,floor_binds,direct_labor_sum,tfp_mean,outputs_sum,demand_sum,wage_ref";

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let out_path = PathBuf::from(args.next().ok_or("missing output path")?);
    let ticks: u64 = args.next().unwrap_or_else(|| "20000".into()).parse()?;
    let preset = args.next().unwrap_or_else(|| "legacy".into());
    let seed: u64 = args.next().unwrap_or_else(|| "42".into()).parse()?;

    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    let policy = if preset == "legacy" {
        let mut physics = WorldPhysics::legacy();
        physics.credit_demand_anchor = CreditDemandAnchor::Off;
        engine.set_world_physics(physics)?;
        PolicyPrimitives::default()
    } else if preset == "marxian" {
        engine.set_world_physics(PhysicsPreset::Marxian.physics())?;
        PolicyPrimitives::default()
    } else {
        let suite = PresetSuite::by_id(&preset).ok_or_else(|| format!("unknown preset {preset}"))?;
        suite.apply_physics(&mut engine)?;
        suite.policy.clone()
    };

    if let Some(spec) = args.next() {
        let mut physics = engine.state.world_physics.clone();
        for item in spec.split(';').filter(|s| !s.is_empty()) {
            let (key, value) = item.split_once('=').ok_or_else(|| format!("bad override {item}"))?;
            let num = || -> Result<f64, Box<dyn Error>> { Ok(value.parse::<f64>()?) };
            match key {
                "phillips_slope" => physics.phillips_slope = num()?,
                "target_employment" => physics.target_employment = num()?,
                "wage_inflation_indexation" => physics.wage_inflation_indexation = num()?,
                "wage_regime" => {
                    physics.wage_regime = match value {
                        "phillips" => sim_core::WageRegime::PhillipsCurve,
                        "rigid_sticky" => sim_core::WageRegime::RigidSticky,
                        "market_clearing" => sim_core::WageRegime::MarketClearing,
                        "marxian" => sim_core::WageRegime::MarxianReserveArmy,
                        other => return Err(format!("unknown wage_regime {other}").into()),
                    }
                }
                "price_regime" => {
                    physics.price_regime = match value {
                        "tatonnement" => sim_core::PriceRegime::ExcessDemandTatonnement,
                        "cost_plus" => sim_core::PriceRegime::CostPlusMarkup,
                        "labor_value" => sim_core::PriceRegime::LaborValueAnchored,
                        "walrasian" => sim_core::PriceRegime::FlexibleWalrasian,
                        "administered" => sim_core::PriceRegime::Administered,
                        "brock_hommes" => sim_core::PriceRegime::BrockHommes,
                        other => return Err(format!("unknown price_regime {other}").into()),
                    }
                }
                "credit_anchor" => {
                    physics.credit_demand_anchor = match value {
                        "on" => CreditDemandAnchor::On,
                        "off" => CreditDemandAnchor::Off,
                        other => return Err(format!("unknown credit_anchor {other}").into()),
                    }
                }
                other => return Err(format!("unknown override {other}").into()),
            }
        }
        engine.set_world_physics(physics)?;
    }

    if let Some(parent) = out_path.parent() {
        fs::create_dir_all(parent)?;
    }
    let mut w = BufWriter::new(File::create(&out_path)?);
    writeln!(w, "{HEADER}")?;

    let mut prev_infl = 0.0_f64;
    let mut prev_emp_rate: Option<f64> = None;
    let target_employment = engine.state.world_physics.target_employment;
    let wage_indexation = engine.state.world_physics.wage_inflation_indexation;
    let phillips_slope = engine.state.world_physics.phillips_slope;
    let wage_regime = engine.state.world_physics.wage_regime;

    for expected in 1..=ticks {
        let report = engine.step(policy.clone())?;
        let residual = engine.state.ledger.net_financial_assets_raw()?;
        if residual != 0_i128 {
            return Err(format!("SFC residual {residual} at tick {}", report.tick).into());
        }
        if report.tick != expected {
            return Err(format!("unexpected tick {} != {expected}", report.tick).into());
        }
        let ledger = &engine.state.ledger;
        let wage = report.nominal_wage;
        let cpi = report.cpi;
        let employed = engine.state.employed_labor;
        let labor_force = engine.state.total_labor_force;
        let real_wage = wage / cpi.max(1e-9);
        let labor_values = engine.state.tech.vertically_integrated_labor_values();
        let labor_value_prices: [f64; sim_core::NUM_SECTORS] =
            std::array::from_fn(|s| wage * labor_values[s]);
        let labor_value_price_index = HouseholdBasket::default().cpi_weights.iter()
            .zip(labor_value_prices)
            .map(|(weight, price)| weight * price)
            .sum::<f64>();
        let unemployment = report.unemployment_rate;
        let wage_share = report.marxian.wage_share;
        let nominal_gdp = report.nominal_gdp;
        let comp_accrued = employed * wage;
        let comp_paid = wage_share * nominal_gdp;
        let firm_deposits: f64 = ledger.firm_deposits.iter().map(|m| m.to_f64()).sum();
        let firm_deposit_min = ledger.firm_deposits.iter().map(|m| m.to_f64()).fold(f64::INFINITY, f64::min);
        let firm_deposit_neg = ledger.firm_deposits.iter().filter(|m| m.raw() < 0).count();
        let price_min = engine.state.prices.iter().copied().fold(f64::INFINITY, f64::min);
        let price_max = engine.state.prices.iter().copied().fold(0.0_f64, f64::max);
        let price_mean = engine.state.prices.iter().sum::<f64>() / engine.state.prices.len() as f64;
        let capital: f64 = ledger.firm_capital_stock.iter().sum();
        let profitable_share = engine.state.finance.sector_tobin_q.iter().filter(|q| **q > 1.0).count() as f64
            / engine.state.finance.sector_tobin_q.len() as f64;
        let real_gdp = report.real_gdp;
        let hh_high = ledger.hh_high_mpc_deposits.to_f64();
        let hh_low = ledger.hh_low_mpc_deposits.to_f64();
        let invest = report.gross_investment_rate;
        let capacity = report.capacity_utilization;
        let loans = ledger.total_loans().to_f64();
        let gov_bonds = ledger.gov_bonds_liab.to_f64();
        let m1 = ledger.total_money_supply_m1().to_f64();
        let car = report.bank_car;
        let shortage = report.shortage_ratio;
        let emp_gap = prev_emp_rate.map(|e| e - target_employment).unwrap_or(f64::NAN);
        let phillips_growth = wage_indexation * prev_infl + phillips_slope * emp_gap;
        let floor_binds = if phillips_growth.is_nan() { 0 } else {
            if matches!(wage_regime, sim_core::WageRegime::PhillipsCurve) && phillips_growth.clamp(-0.10, 0.10) < 0.9975_f64.ln() { 1 } else { 0 }
        };
        let direct_labor_sum: f64 = engine.state.tech.direct_labor.iter().sum();
        let tfp_mean = engine.state.tech.tfp.iter().sum::<f64>() / 12.0;
        let outputs_sum: f64 = engine.state.outputs.iter().sum();
        let demand_sum: f64 = engine.state.demand.iter().sum();
        let wage_ref = engine.state.wage_reference;
        writeln!(
            w,
            "{tick},{wage:.9},{cpi:.9},{real_wage:.9},{labor_value_price_index:.9},{unemployment:.9},{employed:.6},{labor_force:.6},{wage_share:.9},{nominal_gdp:.6},{real_gdp:.6},{comp_accrued:.6},{comp_paid:.6},{hh_high:.6},{hh_low:.6},{invest:.9},{capacity:.9},{loans:.6},{firm_deposits:.6},{gov_bonds:.6},{m1:.6},{car:.9},{shortage:.9},{price_min:.9},{price_mean:.9},{price_max:.9},{capital:.6},{profitable_share:.6},{firm_deposit_min:.6},{firm_deposit_neg},{prev_infl:.9},{emp_gap:.9},{phillips_growth:.9},{floor_binds},{direct_labor_sum:.9},{tfp_mean:.9},{outputs_sum:.6},{demand_sum:.6},{wage_ref:.9}",
            tick = report.tick,
            labor_value_price_index = labor_value_price_index,
        )?;
        prev_infl = report.inflation_monthly;
        prev_emp_rate = Some((engine.state.employed_labor / engine.state.total_labor_force.max(1e-9)).clamp(0.0, 0.99));
    }
    Ok(())
}
