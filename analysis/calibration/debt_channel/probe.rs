use sim_core::{AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, SimulationEngine, TickReport};
use std::error::Error;
use std::fs::OpenOptions;
use std::io::{BufWriter, Write};
use std::path::Path;

const TICKS: u64 = 20_000;
const WINDOW: u64 = 4_000;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;
const HASH_CUTOFF: &[u8] = b",\"effective_lending_rate\":";

fn hash_tick(hash: &mut u64, report: &TickReport, residual: i128) -> Result<(), Box<dyn Error>> {
    let bytes = serde_json::to_vec(report)?;
    let cutoff = bytes.windows(HASH_CUTOFF.len()).position(|window| window == HASH_CUTOFF)
        .ok_or("missing V7 trajectory hash cutoff")?;
    let residual = residual.to_string();
    for byte in bytes[..cutoff].iter().chain(b"}").chain(residual.as_bytes()).chain(b"\n") {
        *hash = (*hash ^ u64::from(*byte)).wrapping_mul(FNV_PRIME);
    }
    Ok(())
}

fn create(path: &Path) -> std::io::Result<BufWriter<std::fs::File>> {
    OpenOptions::new().write(true).create_new(true).open(path).map(BufWriter::new)
}

fn main() -> Result<(), Box<dyn Error>> {
    let args: Vec<_> = std::env::args().collect();
    let [_, phase, scenario, seed, output] = args.as_slice() else {
        return Err("usage: probe <phase> <default|attribution|pilot_SCALE_LIMIT> <seed> <output-dir>".into());
    };
    let seed: u64 = seed.parse()?;
    let mut physics = PhysicsPreset::KeynesianSfc.physics();
    assert_eq!(physics.credit_demand_anchor, CreditDemandAnchor::On);
    assert_eq!(physics.credit_target_gearing, 0.30);
    assert_eq!(physics.labor_dispute_labor_loss_scale, 1.0);
    assert_eq!(physics.wage_share_adjustment, 0.0);
    assert_eq!(physics.wage_share_target, 0.55);
    let credit_limit = if scenario == "attribution" {
        physics.labor_dispute_labor_loss_scale = 0.10;
        physics.wage_share_adjustment = 0.20;
        0.0
    } else if scenario == "default" {
        0.0
    } else {
        #[cfg(debt_attribution)]
        return Err("pilot requires the post-change build".into());
        #[cfg(not(debt_attribution))]
        {
            let fields: Vec<_> = scenario.split('_').collect();
            let ["pilot", scale, limit] = fields.as_slice() else {
                return Err("unknown scenario".into());
            };
            physics.labor_dispute_labor_loss_scale = scale.parse()?;
            physics.wage_share_adjustment = 0.20;
            physics.firm_credit_to_gdp_limit = limit.parse()?;
            physics.firm_credit_to_gdp_limit
        }
    };
    let directory = Path::new(output);
    #[cfg(debt_attribution)]
    let mut tape = if scenario == "attribution" {
        let mut tape = create(&directory.join("attribution_raw.csv"))?;
        writeln!(tape, "tick,opening_loans_raw,after_origination_loans_raw,closing_loans_raw,target_loans_raw,wage_gap_requested_raw,wage_originations_raw,desired_anchor_delta_raw,extra_anchor_requested_raw,extra_anchor_originations_raw,other_originations_raw,repayments_raw,writeoffs_raw,interest_accrued_raw,interest_paid_raw,interest_capitalized_raw,opening_firm_deposits_raw,closing_firm_deposits_raw,nominal_gdp,annual_nominal_gdp_denominator,opening_nominal_capital,firm_wage_bill_raw,firm_wages_paid_raw,admin_wages_raw,loan_stock_residual_raw,sfc_residual_raw")?;
        Some(tape)
    } else {
        None
    };
    #[cfg(not(debt_attribution))]
    assert_ne!(scenario, "attribution", "compile the isolated instrumented build first");
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    engine.set_world_physics(physics)?;
    let policy = PolicyPrimitives::default();
    let mut hash = FNV_OFFSET;
    let mut gdp_sum = 0.0;
    let mut unemp_sum = 0.0;
    let mut wage_sum = 0.0;
    let mut debt_sum = 0.0;
    let mut first_tail_debt_sum = 0.0;
    let mut debt_peak: f64 = 0.0;
    let mut debt_last = 0.0;
    let mut debt_above_1_6 = 0;
    let mut gdp_peak: f64 = 0.0;
    let mut gdp_drawdown: f64 = 0.0;
    for tick in 1..=TICKS {
        #[cfg(debt_attribution)]
        let report = engine.step_with_debt_probe(policy.clone(), tape.as_mut().map(|file| file as &mut dyn Write));
        #[cfg(not(debt_attribution))]
        let report = engine.step(policy.clone());
        let report = report.map_err(|error| format!("{phase} {scenario} seed={seed} tick={tick}: {error}"))?;
        let residual = engine.state.ledger.net_financial_assets_raw()?;
        assert_eq!(residual, 0, "{phase} {scenario} seed={seed} tick={tick}");
        assert_eq!(report.tick, tick);
        hash_tick(&mut hash, &report, residual)?;
        assert!(report.real_gdp.is_finite() && report.real_gdp > 0.0);
        gdp_peak = gdp_peak.max(report.real_gdp);
        gdp_drawdown = gdp_drawdown.max((gdp_peak - report.real_gdp) / gdp_peak * 100.0);
        if tick > TICKS - WINDOW {
            gdp_sum += report.real_gdp;
            unemp_sum += report.unemployment_rate;
            wage_sum += report.marxian.wage_share;
            let debt = report.private_debt_to_gdp_annual;
            assert!(debt.is_finite());
            debt_sum += debt;
            if tick <= TICKS - WINDOW / 2 {
                first_tail_debt_sum += debt;
            }
            debt_above_1_6 += u64::from(debt > 1.6);
            debt_peak = debt_peak.max(debt);
            debt_last = debt;
        }
    }
    #[cfg(debt_attribution)]
    if let Some(mut tape) = tape {
        tape.flush()?;
    }
    let window = WINDOW as f64;
    let physics = &engine.state.world_physics;
    let mut proof = create(&directory.join(format!("{phase}_{scenario}_{seed}.csv")))?;
    writeln!(proof, "phase,scenario,seed,ticks,sfc_checks,max_abs_sfc_residual_raw,trajectory_fnv1a64,strike_scale,wage_adjustment,wage_target,anchor_gearing,real_gdp_mean,unemployment_mean_pct,wage_share_mean_pct,debt_gdp_mean,debt_gdp_first_half_mean,debt_gdp_second_half_mean,debt_gdp_max,debt_gdp_final,debt_gdp_above_1_6_ticks,real_gdp_drawdown_pct,firm_credit_to_gdp_limit")?;
    writeln!(proof, "{phase},{scenario},{seed},{TICKS},{TICKS},0,{hash:016x},{},{},{},{},{},{},{},{},{},{},{debt_peak},{debt_last},{debt_above_1_6},{gdp_drawdown},{credit_limit}",
        physics.labor_dispute_labor_loss_scale, physics.wage_share_adjustment, physics.wage_share_target, physics.credit_target_gearing,
        gdp_sum / window, unemp_sum / window * 100.0, wage_sum / window * 100.0, debt_sum / window,
        first_tail_debt_sum / (window / 2.0), (debt_sum - first_tail_debt_sum) / (window / 2.0))?;
    proof.flush()?;
    eprintln!("{phase} {scenario} seed={seed} ticks={TICKS} max_abs_sfc_residual_raw=0 fnv={hash:016x}");
    Ok(())
}
