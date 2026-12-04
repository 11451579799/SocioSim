#[path = "calibration_common/historical_events.rs"]
mod historical_events;

use historical_events::{HistoricalEvent, ShockMonth};
use rayon::prelude::*;
use serde::Serialize;
use sim_core::{
    AblationConfig, Account, ExogenousShock, Money, NominalAnchor, PolicyPrimitives, PresetSuite,
    SimulationEngine, WorldPhysics,
};
use std::{fs, io, path::PathBuf};

const SEEDS: [u64; 12] = [
    7001, 7013, 7027, 7039, 7057, 7069, 7081, 7103, 7121, 7151, 7177, 7193,
];
const BURN_IN: usize = 1_440;
const MONTHS: usize = 24;
const ACTIVE_MONTHS: usize = 6;
const RATE_CUT: f64 = 0.01;
const TRANSFER: f64 = 0.02;
type RunResult<T> = Result<T, Box<dyn std::error::Error + Send + Sync>>;

#[derive(Clone, Copy, Serialize)]
struct Profile {
    labor: f64,
    investment: f64,
    finance: f64,
}

impl Profile {
    fn grid() -> Vec<Self> {
        let mut grid = vec![Self {
            labor: 1.0,
            investment: 1.0,
            finance: 1.0,
        }];
        for labor in [0.75, 1.25] {
            for investment in [0.75, 1.25] {
                for finance in [0.75, 1.25] {
                    grid.push(Self {
                        labor,
                        investment,
                        finance,
                    });
                }
            }
        }
        grid
    }

    fn apply(self, mut physics: WorldPhysics) -> WorldPhysics {
        if let Some(matching) = &mut physics.labor_market_matching {
            if let Some(adjustment) = &mut matching.job_adjustment {
                adjustment.hiring_sensitivity =
                    (self.labor * adjustment.hiring_sensitivity).min(32.0);
                adjustment.layoff_sensitivity =
                    (self.labor * adjustment.layoff_sensitivity).min(8.0);
            } else {
                matching.matching_efficiency = (self.labor * matching.matching_efficiency).min(1.0);
            }
        }
        physics.investment_adjustment_speed =
            (self.investment * physics.investment_adjustment_speed).min(1.0);
        physics.external_finance_elasticity =
            (self.finance * physics.external_finance_elasticity).min(4.0);
        physics
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Strategy {
    Unchanged,
    RateCut,
    Transfer,
    Both,
}

impl Strategy {
    fn policy(self, baseline: &PolicyPrimitives) -> PolicyPrimitives {
        let mut policy = baseline.clone();
        if matches!(self, Self::RateCut | Self::Both) {
            policy.policy_interest_rate = (policy.policy_interest_rate - RATE_CUT).max(0.0);
        }
        if matches!(self, Self::Transfer | Self::Both) {
            policy.welfare_transfer_share += TRANSFER;
        }
        policy
    }
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
enum Anchor {
    Native,
    Rebased,
}

#[derive(Clone, Copy)]
enum Input<'a> {
    Historical(&'a [ShockMonth]),
    Temporary(ExogenousShock),
    BankCapital,
}

#[derive(Clone, Copy)]
struct Case<'a> {
    id: &'a str,
    anchor: Anchor,
    input: Input<'a>,
}

impl Case<'_> {
    fn opening(
        self,
        opening: &SimulationEngine,
        policy: &PolicyPrimitives,
    ) -> (SimulationEngine, Money, Money) {
        let mut engine = opening.fork();
        engine.set_debug_log_capacity(1);
        if matches!(self.anchor, Anchor::Rebased)
            && engine.state.world_physics.nominal_anchor == NominalAnchor::PriceLevelTarget
        {
            engine.state.price_level_anchor = Some(engine.state.cpi);
            engine.state.price_level_anchor_tick = Some(engine.state.tick + 1);
        }
        let mut loss = Money::ZERO;
        let mut liquidity = Money::ZERO;
        if matches!(self.input, Input::BankCapital) {
            let ledger = &mut engine.state.ledger;
            let (equity, rwa) = ledger.bank_car_components();
            loss = Money::from_f64((equity - (policy.car_minimum - 0.02) * rwa).max(0.0));
            ledger.transfer_deposits(Account::CommercialBank, Account::RestOfWorld, loss);
            let need = (policy.lcr_minimum + 0.01) * ledger.bank_deposits_liab.to_f64()
                - ledger.bank_reserves.to_f64();
            liquidity = ledger
                .extend_lolr_liquidity(Money::from_f64(need.max(0.0)), policy.lolr_facility_cap);
        }
        if let Input::Temporary(shock) = self.input {
            engine.trigger_shock(shock, ACTIVE_MONTHS as u64);
        }
        (engine, loss, liquidity)
    }
}

#[derive(Serialize)]
struct Month {
    real_gdp: f64,
    employment: f64,
    // The scoring script consumes shortage in frozen base-period value.
    shortage: f64,
    shortage_legacy_quantity: f64,
    shortage_financing: f64,
    cpi: f64,
    public_debt: f64,
    private_debt: f64,
    lending_rate: f64,
    orders: f64,
    bottleneck: f64,
    opening_car: f64,
    opening_lcr: f64,
    bank_capacity: f64,
    borrower_headroom: f64,
    bank_capital_binding: bool,
    real_originations: f64,
    real_interest_paid: f64,
    real_high_mpc_deposits: f64,
    real_low_mpc_deposits: f64,
    real_firm_deposits: f64,
    real_bank_equity: f64,
    real_gov_bonds: f64,
    real_firm_principal: f64,
    thin_employer_hours: f64,
    typical_employer_hours: f64,
    liquid_employer_hours: f64,
    employer_exits: usize,
}

#[derive(Serialize)]
struct Trajectory {
    strategy: Strategy,
    months: Vec<Month>,
}

#[derive(Serialize)]
struct Record<'a> {
    case: &'a str,
    anchor: Anchor,
    bank_loss_raw: String,
    bank_loss_pct_opening_annual_gdp: f64,
    liquidity_support_raw: String,
    paths: Vec<Trajectory>,
}

#[derive(Serialize)]
struct WorldRun<'a> {
    seed: u64,
    profile: usize,
    cases: Vec<Record<'a>>,
}

fn trajectory(
    opening: &SimulationEngine,
    baseline: &PolicyPrimitives,
    case: Case<'_>,
    strategy: Strategy,
) -> RunResult<Trajectory> {
    let mut engine = opening.fork();
    let experiment = strategy.policy(baseline);
    let base_prices = engine.state.prices;
    let base_cpi = engine.state.cpi;
    let mut months = Vec::with_capacity(MONTHS);
    for i in 0..MONTHS {
        if let Input::Historical(path) = case.input {
            engine.trigger_intense_financial_panic(path[i].intensity, 1)?;
        }
        let policy = if i < ACTIVE_MONTHS {
            &experiment
        } else {
            baseline
        };
        let opening_cpi = engine.state.cpi;
        let opening_car = engine.state.ledger.bank_car();
        let opening_lcr = engine.state.ledger.bank_lcr();
        let (report, audit) = engine.step_with_payroll_credit_audit(policy.clone())?;
        let ledger = &engine.state.ledger;
        let residual = ledger.net_financial_assets_raw()?;
        if residual != 0 {
            return Err(format!(
                "{} at tick {} has raw SFC residual {residual}",
                case.id, report.tick
            )
            .into());
        }
        let debug = engine
            .debug_log()
            .last()
            .and_then(|row| row.m1.as_ref())
            .unwrap();
        let paid_interest = -debug.reconciliation.sources_raw["commercial_bank_interest_and_fees"]
            .as_ref()
            .ok_or("missing paid interest audit")?
            .parse::<i128>()?;
        let employer_hours = report
            .labor_market_flows
            .as_ref()
            .and_then(|flows| flows.firm_employment.as_ref())
            .map(|firms| {
                firms
                    .employers
                    .map(|employer| employer.hours / engine.state.total_labor_force)
            })
            .unwrap_or([0.0; 3]);
        let employer_exits = report
            .labor_market_flows
            .as_ref()
            .and_then(|flows| flows.firm_employment.as_ref())
            .map_or(0, |firms| {
                firms.employers.iter().map(|employer| employer.exits).sum()
            });
        let goods_shortage = report.goods_shortage.as_ref().ok_or("missing goods shortage report")?;
        months.push(Month {
            real_gdp: report.real_gdp,
            employment: 1.0 - report.unemployment_rate,
            shortage: report.shortage_ratio,
            shortage_legacy_quantity: goods_shortage.legacy_quantity_ratio,
            shortage_financing: goods_shortage.financing_gap_ratio,
            cpi: report.cpi,
            public_debt: report.gov_debt_to_gdp_annual,
            private_debt: report.private_debt_to_gdp_annual,
            lending_rate: report.effective_lending_rate,
            orders: engine
                .state
                .demand
                .iter()
                .zip(base_prices)
                .map(|(quantity, price)| quantity * price)
                .sum::<f64>()
                / base_cpi,
            bottleneck: report.supply_chain_bottleneck,
            opening_car,
            opening_lcr,
            bank_capacity: audit.bank_origination_capacity.to_f64(),
            borrower_headroom: audit.working_capital_headroom.to_f64(),
            bank_capital_binding: opening_car < policy.car_minimum + audit.bank_capital_buffer
                && opening_lcr > policy.lcr_minimum
                && audit.bank_origination_capacity < audit.working_capital_headroom,
            real_originations: audit.bank_originations.to_f64() / opening_cpi,
            real_interest_paid: Money(paid_interest).to_f64() / opening_cpi,
            real_high_mpc_deposits: ledger.hh_high_mpc_deposits.to_f64() / report.cpi,
            real_low_mpc_deposits: ledger.hh_low_mpc_deposits.to_f64() / report.cpi,
            real_firm_deposits: ledger
                .firm_deposits
                .iter()
                .map(|deposits| deposits.to_f64())
                .sum::<f64>()
                / report.cpi,
            real_bank_equity: ledger.bank_equity().to_f64() / report.cpi,
            real_gov_bonds: ledger.gov_bonds_liab.to_f64() / report.cpi,
            real_firm_principal: ledger.total_loans().to_f64() / report.cpi,
            thin_employer_hours: employer_hours[0],
            typical_employer_hours: employer_hours[1],
            liquid_employer_hours: employer_hours[2],
            employer_exits,
        });
    }
    Ok(Trajectory { strategy, months })
}

fn run_case<'a>(
    opening: &SimulationEngine,
    baseline: &PolicyPrimitives,
    case: Case<'a>,
) -> RunResult<Record<'a>> {
    let (start, loss, liquidity) = case.opening(opening, baseline);
    let strategies: &[Strategy] = if matches!(case.input, Input::Historical(_)) {
        &[
            Strategy::Unchanged,
            Strategy::RateCut,
            Strategy::Transfer,
            Strategy::Both,
        ]
    } else {
        &[Strategy::Unchanged, Strategy::RateCut]
    };
    let paths = strategies
        .iter()
        .map(|&strategy| trajectory(&start, baseline, case, strategy))
        .collect::<RunResult<_>>()?;
    Ok(Record {
        case: case.id,
        anchor: case.anchor,
        bank_loss_raw: loss.raw().to_string(),
        bank_loss_pct_opening_annual_gdp: 100.0 * loss.to_f64()
            / (12.0 * opening.state.last_nominal_gdp.unwrap()),
        liquidity_support_raw: liquidity.raw().to_string(),
        paths,
    })
}

#[derive(Serialize)]
struct HistoricalInput {
    episode: &'static str,
    month: String,
    lagged_nfci: f64,
    intensity: f64,
}

fn run() -> RunResult<()> {
    let mut suite_id = "reality_policy_candidate".to_string();
    let mut out = PathBuf::from("target/policy-robustness");
    let mut synthetic_only = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--suite" => suite_id = args.next().ok_or("--suite needs a name")?,
            "--out" => out = PathBuf::from(args.next().ok_or("--out needs a directory")?),
            "--synthetic-only" => synthetic_only = true,
            _ => return Err(format!("unknown argument {arg}").into()),
        }
    }
    let suite = PresetSuite::by_id(&suite_id).ok_or("unknown preset suite")?;
    let events = if synthetic_only {
        Vec::new()
    } else {
        [
            HistoricalEvent::FinancialCrisis2008,
            HistoricalEvent::FinancialStress2020,
        ]
        .into_iter()
        .map(|event| Ok((event, event.shock_path().map_err(|e| e.to_string())?)))
        .collect::<RunResult<Vec<_>>>()?
    };
    let mut cases = Vec::new();
    let mut history = Vec::new();
    for (event, path) in &events {
        for anchor in [Anchor::Native, Anchor::Rebased] {
            cases.push(Case {
                id: event.id(),
                anchor,
                input: Input::Historical(path),
            });
        }
        history.extend(path[..MONTHS].iter().map(|row| HistoricalInput {
            episode: event.id(),
            month: format!("{}-{:02}", row.year, row.month),
            lagged_nfci: row.lagged_nfci,
            intensity: row.intensity,
        }));
    }
    for (id, input) in [
        ("unconstrained", Input::Temporary(ExogenousShock::None)),
        (
            "order_shortfall",
            Input::Temporary(ExogenousShock::GlobalRecession),
        ),
        ("bank_capital", Input::BankCapital),
        (
            "input_shortage",
            Input::Temporary(ExogenousShock::GlobalSupplyChainShock),
        ),
    ] {
        cases.push(Case {
            id,
            anchor: Anchor::Rebased,
            input,
        });
    }
    let profiles = Profile::grid();
    let physics: Vec<_> = profiles
        .iter()
        .map(|profile| profile.apply(suite.physics.clone()))
        .collect();
    let jobs: Vec<_> = (0..profiles.len())
        .flat_map(|profile| SEEDS.map(|seed| (profile, seed)))
        .collect();
    let runs: Vec<WorldRun<'_>> = jobs
        .par_iter()
        .map(|&(profile, seed)| {
            let mut opening = SimulationEngine::new(seed, AblationConfig::default());
            opening.set_world_physics(physics[profile].clone())?;
            for _ in 0..BURN_IN {
                opening.step(suite.policy.clone())?;
            }
            let outcomes = cases
                .iter()
                .map(|&case| run_case(&opening, &suite.policy, case))
                .collect::<RunResult<_>>()?;
            Ok(WorldRun {
                seed,
                profile,
                cases: outcomes,
            })
        })
        .collect::<RunResult<_>>()?;
    let audited = runs
        .iter()
        .flat_map(|run| &run.cases)
        .flat_map(|case| &case.paths)
        .map(|path| path.months.len())
        .sum::<usize>();
    let manifest = serde_json::json!({
        "protocol": "policy-robustness-v1",
        "suite": suite_id,
        "burn_in_months": BURN_IN,
        "horizon_months": MONTHS,
        "policy_months": ACTIVE_MONTHS,
        "seeds": SEEDS,
        "profiles": profiles,
        "physics": physics,
        "opening_policy": suite.policy,
        "historical_inputs": history,
        "monthly_sfc_checks": runs.len() * BURN_IN + audited,
        "max_abs_sfc_raw": "0",
    });
    fs::create_dir_all(&out)?;
    serde_json::to_writer_pretty(
        io::BufWriter::new(fs::File::create(out.join("manifest.json"))?),
        &manifest,
    )?;
    let mut trace = io::BufWriter::new(fs::File::create(out.join("runs.jsonl"))?);
    use io::Write;
    for run in runs {
        serde_json::to_writer(&mut trace, &run)?;
        writeln!(trace)?;
    }
    trace.flush()?;
    println!(
        "{suite_id}: {} seed/profile combinations, {audited} paired observation months, exact SFC residual 0",
        jobs.len()
    );
    Ok(())
}

fn main() -> RunResult<()> {
    run()
}
