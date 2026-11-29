use sim_core::{AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, SimulationEngine, TickReport, WageRegime};
use std::{error::Error, fs::{self, File}, io::{BufWriter, Write}, path::PathBuf};

const TICKS: usize = 20_000;
const WINDOW: usize = TICKS / 5;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn old_report_bytes(report: &TickReport) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(report).expect("report serialization");
    let marker = b",\"effective_lending_rate\":";
    let start = bytes.windows(marker.len()).position(|w| w == marker).expect("diagnostic suffix");
    let suffix = std::str::from_utf8(&bytes[start..]).unwrap();
    let keys = ["effective_lending_rate", "labor_supply_elasticity_effective", "nominal_anchor_gap", "credit_target_stock", "credit_target_debt_gdp", "credit_target_gearing", "credit_gap_to_target", "rationed_demand"];
    let mut wrapped = vec![b'{']; wrapped.extend_from_slice(&bytes[start + 1..]);
    let parsed: serde_json::Value = serde_json::from_slice(&wrapped).expect("suffix object");
    let mut got: Vec<_> = parsed.as_object().unwrap().keys().map(String::as_str).collect(); got.sort_unstable();
    let mut expected = keys.to_vec(); expected.sort_unstable(); assert_eq!(got, expected);
    let mut prior = 0;
    for key in keys { let at = suffix[prior..].find(&format!("\"{key}\":")).expect("original order"); prior += at + key.len() + 3; }
    bytes.truncate(start); bytes.push(b'}'); bytes
}

#[derive(Clone, Copy)]
struct Candidate {
    label: &'static str, preset: PhysicsPreset, f1: f64, f2: f64,
    output_orders: f64, labor_intensity: f64, labor_retention: f64,
    direct_labor_floor: f64, public_jobs: f64,
}

fn candidates() -> [Candidate; 12] {
    [
        Candidate { label: "legacy_off_off", preset: PhysicsPreset::Legacy, f1: 0.0, f2: 0.0, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "legacy_f1_002", preset: PhysicsPreset::Legacy, f1: 0.02, f2: 0.0, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "legacy_f2_0005", preset: PhysicsPreset::Legacy, f1: 0.0, f2: 0.005, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "legacy_f1_002_f2_0005", preset: PhysicsPreset::Legacy, f1: 0.02, f2: 0.005, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "marxian_f2_off", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.0, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "marxian_f2_0005", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.005, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "marxian_h1_output_orders", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.0, output_orders: 0.10, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "marxian_h2_labor_intensity", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.0, output_orders: 0.0, labor_intensity: 0.25, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "marxian_h3_labor_retention", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.0, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.25, direct_labor_floor: 0.0, public_jobs: 0.0 },
        Candidate { label: "marxian_h4_direct_labor_floor", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.0, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.15, public_jobs: 0.0 },
        Candidate { label: "marxian_h5_public_jobs", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.0, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.0, public_jobs: 0.05 },
        Candidate { label: "marxian_combo_h4_h5", preset: PhysicsPreset::Marxian, f1: 0.0, f2: 0.0, output_orders: 0.0, labor_intensity: 0.0, labor_retention: 0.0, direct_labor_floor: 0.15, public_jobs: 0.05 },
    ]
}

struct Cell { out: Vec<f64>, wage_share: Vec<f64>, unemp: Vec<f64>, debt: Vec<f64>, min_wage_share: f64, min_employment: f64, debt_positive_ticks: usize, hash: u64 }

fn baseline_hash(preset: PhysicsPreset, seed: u64) -> &'static str {
    match (preset, seed) {
        (PhysicsPreset::Legacy, 42) => "6bcdba2c2eb05175",
        (PhysicsPreset::Legacy, 1) => "6401551b7ebdea70",
        (PhysicsPreset::Legacy, 2) => "41fa5559ea04602b",
        (PhysicsPreset::Marxian, 42) => "e786a3252f904e15",
        (_, _) => "NA",
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    let dir = PathBuf::from(args.next().unwrap_or_else(|| "analysis/preset_impl/wage_task2/v5_candidates".into()));
    let mut seeds = vec![42_u64];
    let mut filter: Option<Vec<String>> = None;
    for arg in args {
        if let Some(values) = arg.strip_prefix("seeds=") { seeds = values.split(',').map(str::parse).collect::<Result<Vec<_>, _>>()?; }
        else if let Some(values) = arg.strip_prefix("candidates=") { filter = Some(values.split(',').map(str::to_owned).collect()); }
        else { return Err(format!("unknown argument {arg}; expected seeds=a,b or candidates=id,id").into()); }
    }
    fs::create_dir_all(&dir)?;
    let mut summary = BufWriter::new(File::create(dir.join("trial_20k.csv"))?);
    let mut trace = BufWriter::new(File::create(dir.join("trial_trace.csv"))?);
    writeln!(summary,"candidate,preset,seed,ticks,sfc_checks,max_abs_sfc_raw,trajectory_hash,reference_v4_hash,first20_mean_real_gdp,last20_mean_real_gdp,gdp_change_pct,first20_mean_unemployment,last20_mean_unemployment,unemployment_delta_pp,late20_mean_wage_share,late20_mean_debt_gdp,terminal1000_min_wage_share,terminal1000_min_employment,terminal1000_debt_positive_ticks,g3_gdp_pass,g3_unemployment_pass,g3_terminal_wage_share_pass,g3_terminal_employment_pass,g3_terminal_debt_pass,g3_overall_pass")?;
    writeln!(trace,"candidate,seed,tick,real_gdp,nominal_gdp,cpi,nominal_wage,wage_share,employment_rate,unemployment,annual_debt_gdp,shortage,exact_sfc_raw")?;
    for candidate in candidates().into_iter().filter(|c| filter.as_ref().is_none_or(|ids| ids.iter().any(|id| id == c.label))) {
      for seed in &seeds {
        let seed = *seed;
        let mut engine = SimulationEngine::new(seed, AblationConfig::default());
        let mut physics = candidate.preset.physics();
        physics.credit_demand_anchor = CreditDemandAnchor::On;
        physics.credit_target_gearing = 0.30;
        physics.task_reinstatement_feedback = candidate.f2;
        physics.real_wage_norm_adjustment = candidate.f1;
        physics.employment_shortfall_output_feedback = candidate.output_orders;
        physics.employment_shortfall_labor_intensity = candidate.labor_intensity;
        physics.employment_shortfall_labor_retention = candidate.labor_retention;
        physics.employment_shortfall_direct_labor_floor = candidate.direct_labor_floor;
        physics.employment_shortfall_public_jobs = candidate.public_jobs;
        engine.set_world_physics(physics.clone())?;
        assert_eq!(engine.state.world_physics.credit_demand_anchor, CreditDemandAnchor::On);
        assert_eq!(engine.state.world_physics.credit_target_gearing, 0.30);
        if candidate.f1 > 0.0 { assert_eq!(physics.wage_regime, WageRegime::PhillipsCurve); }
        let policy = PolicyPrimitives::default();
        let mut cell = Cell { out: Vec::with_capacity(TICKS), wage_share: Vec::with_capacity(TICKS), unemp: Vec::with_capacity(TICKS), debt: Vec::with_capacity(TICKS), min_wage_share: f64::INFINITY, min_employment: f64::INFINITY, debt_positive_ticks: 0, hash: FNV_OFFSET };
        for tick in 1..=TICKS {
            let report = match engine.step(policy.clone()) {
                Ok(r) => r,
                Err(e) => {
                    let raw = engine.state.ledger.net_financial_assets_raw().unwrap_or(i128::MIN);
                    fs::write(dir.join("failure.txt"), format!("candidate={} preset={:?} seed=42 tick={tick} raw_i128={raw} error={e}\n", candidate.label, candidate.preset))?;
                    return Err(e.into());
                }
            };
            let raw = engine.state.ledger.net_financial_assets_raw()?;
            if raw != 0 { fs::write(dir.join("failure.txt"), format!("candidate={} preset={:?} seed=42 tick={} raw_i128={raw}\n", candidate.label, candidate.preset, report.tick))?; return Err("exact SFC residual".into()); }
            assert_eq!(report.tick as usize, tick);
            let bytes = old_report_bytes(&report);
            for byte in bytes.iter().chain(raw.to_string().as_bytes()) { cell.hash ^= u64::from(*byte); cell.hash = cell.hash.wrapping_mul(FNV_PRIME); }
            cell.hash ^= b'\n' as u64; cell.hash = cell.hash.wrapping_mul(FNV_PRIME);
            cell.out.push(report.real_gdp);
            cell.wage_share.push(report.marxian.wage_share);
            cell.unemp.push(report.unemployment_rate);
            cell.debt.push(report.private_debt_to_gdp_annual);
            if tick > TICKS - 1_000 {
                cell.min_wage_share = cell.min_wage_share.min(report.marxian.wage_share);
                cell.min_employment = cell.min_employment.min(report.marxian.employment_rate);
                if engine.state.ledger.total_loans().raw() > 0 { cell.debt_positive_ticks += 1; }
            }
            if tick <= 12 || tick % 1_000 == 0 || tick == 4_000 || tick == 16_001 {
            writeln!(trace,"{},{seed},{tick},{:.12},{:.12},{:.12},{:.12e},{:.12e},{:.12},{:.12},{:.12},{:.12},{raw}",candidate.label,report.real_gdp,report.nominal_gdp,report.cpi,report.nominal_wage,report.marxian.wage_share,report.marxian.employment_rate,report.unemployment_rate,report.private_debt_to_gdp_annual,report.shortage_ratio)?;
            }
            if tick % 1_000 == 0 { println!("candidate={} seed={seed} tick={tick}/{TICKS}",candidate.label); }
        }
        let mean = |v: &[f64]| v.iter().sum::<f64>() / v.len() as f64;
        let gdp_early = mean(&cell.out[..WINDOW]); let gdp_late = mean(&cell.out[TICKS-WINDOW..]);
        let unemp_early = mean(&cell.unemp[..WINDOW]); let unemp_late = mean(&cell.unemp[TICKS-WINDOW..]);
        let wage_share_late = mean(&cell.wage_share[TICKS-WINDOW..]);
        let debt_late = mean(&cell.debt[TICKS-WINDOW..]);
        let gdp_change = 100.0 * (gdp_late / gdp_early - 1.0);
        let unemployment_delta = 100.0 * (unemp_late - unemp_early);
        let gdp_pass = gdp_change.abs() <= 10.0;
        let unemp_pass = unemployment_delta.abs() <= 5.0;
        let wage_pass = cell.min_wage_share > 0.01;
        let employment_pass = cell.min_employment > 0.05;
        let debt_pass = cell.debt_positive_ticks == 1_000;
        let pass = gdp_pass && unemp_pass && wage_pass && employment_pass && debt_pass;
        let min_wage_share = cell.min_wage_share;
        let min_employment = cell.min_employment;
        let debt_positive_ticks = cell.debt_positive_ticks;
        writeln!(summary,"{},{:?},{seed},{TICKS},{TICKS},0,{:016x},{},{gdp_early:.12},{gdp_late:.12},{gdp_change:.9},{unemp_early:.12},{unemp_late:.12},{unemployment_delta:.9},{wage_share_late:.12e},{debt_late:.12},{min_wage_share:.12},{min_employment:.12},{debt_positive_ticks},{},{},{},{},{},{}",candidate.label,candidate.preset,cell.hash,baseline_hash(candidate.preset,seed),pass_text(gdp_pass),pass_text(unemp_pass),pass_text(wage_pass),pass_text(employment_pass),pass_text(debt_pass),pass_text(pass))?;
      }
    }
    Ok(())
}

fn pass_text(value: bool) -> &'static str { if value { "pass" } else { "fail" } }
