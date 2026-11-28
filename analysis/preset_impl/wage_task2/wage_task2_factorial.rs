use sim_core::{AblationConfig, CreditDemandAnchor, PhysicsPreset, PolicyPrimitives, SimulationEngine, TickReport};
use std::{error::Error, fs::{self, File}, io::{BufWriter, Write}, path::PathBuf};

const N: usize = 20_000;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

fn pre_axis_bytes(report: &TickReport) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(report).expect("report JSON");
    let marker = b",\"effective_lending_rate\":";
    let start = bytes.windows(marker.len()).position(|w| w == marker).expect("diagnostic suffix");
    let suffix = std::str::from_utf8(&bytes[start..]).unwrap();
    let keys = ["effective_lending_rate", "labor_supply_elasticity_effective", "nominal_anchor_gap", "credit_target_stock", "credit_target_debt_gdp", "credit_target_gearing", "credit_gap_to_target", "rationed_demand"];
    let mut wrapped = vec![b'{']; wrapped.extend_from_slice(&bytes[start + 1..]);
    let parsed: serde_json::Value = serde_json::from_slice(&wrapped).expect("diagnostic suffix JSON");
    let mut actual: Vec<_> = parsed.as_object().unwrap().keys().map(String::as_str).collect(); actual.sort_unstable();
    let mut expected = keys.to_vec(); expected.sort_unstable(); assert_eq!(actual, expected);
    let mut prior = 0;
    for key in keys { let found = suffix[prior..].find(&format!("\"{key}\":")).unwrap(); prior += found + key.len() + 3; }
    assert!(suffix.ends_with('}')); bytes.truncate(start); bytes.push(b'}'); bytes
}

#[derive(Clone, Copy)]
enum Freeze { None, Direct, Tfp, Both }
impl Freeze { fn name(self) -> &'static str { match self { Self::None=>"evolve_both", Self::Direct=>"hold_direct_labor", Self::Tfp=>"hold_tfp", Self::Both=>"hold_both" } } }

fn env_values(name: &str, values: &[f64]) { unsafe { std::env::set_var(name, values.iter().map(|x| format!("{x:.17}")).collect::<Vec<_>>().join(",")); } }
fn clear_env() { unsafe { std::env::remove_var("SOCIO_DIAG_FREEZE_DIRECT_LABOR"); std::env::remove_var("SOCIO_DIAG_FREEZE_TFP"); } }

fn run(preset: PhysicsPreset, freeze: Freeze, summary: &mut dyn Write, trace: &mut dyn Write) -> Result<(), Box<dyn Error>> {
    clear_env();
    let mut engine = SimulationEngine::new(42, AblationConfig::default());
    let mut physics = preset.physics();
    physics.credit_demand_anchor = CreditDemandAnchor::On;
    physics.credit_target_gearing = 0.30;
    engine.set_world_physics(physics)?;
    let policy = PolicyPrimitives::default();
    let opening_direct = engine.state.tech.direct_labor;
    let opening_tfp = engine.state.tech.tfp;
    if matches!(freeze, Freeze::Direct | Freeze::Both) { env_values("SOCIO_DIAG_FREEZE_DIRECT_LABOR", &opening_direct); }
    if matches!(freeze, Freeze::Tfp | Freeze::Both) { env_values("SOCIO_DIAG_FREEZE_TFP", &opening_tfp); }

    let mut hash = FNV_OFFSET;
    let mut gdp = Vec::with_capacity(N);
    let mut wage_share = Vec::with_capacity(N);
    let mut unemployment = Vec::with_capacity(N);
    let mut wage = Vec::with_capacity(N);
    let mut cpi = Vec::with_capacity(N);
    let mut deflator = Vec::with_capacity(N);
    let mut debt = Vec::with_capacity(N);
    let mut shortage = Vec::with_capacity(N);
    let mut floors = 0usize;
    let mut exact_zero_wage = 0usize;
    for tick in 1..=N {
        let report = engine.step(policy.clone())?;
        let raw = engine.state.ledger.net_financial_assets_raw()?;
        if raw != 0 { return Err(format!("SFC failure preset={preset:?} freeze={} tick={tick} raw_i128={raw}", freeze.name()).into()); }
        assert_eq!(report.tick as usize, tick);
        if matches!(freeze, Freeze::Direct | Freeze::Both) { assert_eq!(engine.state.tech.direct_labor, opening_direct, "direct_labor drift preset={preset:?} freeze={} tick={tick}", freeze.name()); }
        if matches!(freeze, Freeze::Tfp | Freeze::Both) { assert_eq!(engine.state.tech.tfp, opening_tfp, "TFP drift preset={preset:?} freeze={} tick={tick}", freeze.name()); }
        let bytes = pre_axis_bytes(&report);
        for b in bytes.iter().chain(raw.to_string().as_bytes()) { hash ^= u64::from(*b); hash = hash.wrapping_mul(FNV_PRIME); }
        hash ^= b'\n' as u64; hash = hash.wrapping_mul(FNV_PRIME);
        gdp.push(report.real_gdp); wage_share.push(report.marxian.wage_share); unemployment.push(report.unemployment_rate);
        wage.push(report.nominal_wage); cpi.push(report.cpi); deflator.push(report.nominal_gdp / report.real_gdp.max(1e-12));
        debt.push(report.private_debt_to_gdp_annual); shortage.push(report.shortage_ratio);
        floors += usize::from(engine.diagnostic_wage_floor_binds);
        exact_zero_wage += usize::from(report.nominal_wage == 0.0);
        if tick <= 12 || tick % 1000 == 0 || matches!(tick, 6315 | 7942 | 16665 | 16666 | 16667 | 16001 | 17000 | 18000 | 19000 | 20000) {
            let real_gdp = report.real_gdp;
            let nominal_gdp = report.nominal_gdp;
            let cpi_now = report.cpi;
            let deflator_now = report.nominal_gdp/report.real_gdp.max(1e-12);
            let wage_now = report.nominal_wage;
            let share_now = report.marxian.wage_share;
            let unemp_now = report.unemployment_rate;
            let shortage_now = report.shortage_ratio;
            let desired_labor = engine.diagnostic_labor[0];
            let labor_cap = engine.diagnostic_labor[1];
            let labor_scale = engine.diagnostic_labor[2];
            let actual_labor = engine.diagnostic_labor[3];
            let direct_sum = engine.state.tech.direct_labor.iter().sum::<f64>();
            let tfp_mean = engine.state.tech.tfp.iter().sum::<f64>()/12.0;
            let debt_gdp = report.private_debt_to_gdp_annual;
            writeln!(trace, "{preset:?},{},{tick},{real_gdp:.12},{nominal_gdp:.12},{cpi_now:.12},{deflator_now:.12},{wage_now:.12},{share_now:.12},{unemp_now:.12},{shortage_now:.12},{desired_labor:.12},{labor_cap:.12},{labor_scale:.12},{actual_labor:.12},{direct_sum:.12},{tfp_mean:.12},{debt_gdp:.12},{raw}", freeze.name())?;
        }
        if tick % 1000 == 0 { println!("factorial preset={preset:?} freeze={} tick={tick}/{N}", freeze.name()); }
    }
    let mean = |xs: &[f64], from: usize| xs[from..].iter().sum::<f64>() / (xs.len()-from) as f64;
    let late = N * 4 / 5;
    let gdp_first20 = mean(&gdp, 0);
    let gdp_last20 = mean(&gdp, late);
    let late_share = mean(&wage_share, late);
    let late_unemp = mean(&unemployment, late);
    let late_debt = mean(&debt, late);
    let late_shortage = mean(&shortage, late);
    let late_wage = mean(&wage, late);
    let late_cpi = mean(&cpi, late);
    let late_deflator = mean(&deflator, late);
    let late_direct: f64 = engine.state.tech.direct_labor.iter().sum();
    let late_tfp: f64 = engine.state.tech.tfp.iter().sum::<f64>()/12.0;
    let gdp_tick1 = gdp[0]; let gdp_terminal = *gdp.last().unwrap(); let regression = 100.0*(gdp_last20/gdp_first20-1.0);
    let floor_share = floors as f64/N as f64; let zero_wage_share = exact_zero_wage as f64/N as f64;
    let min_wage = wage.iter().copied().fold(f64::INFINITY, f64::min); let max_wage = wage.iter().copied().fold(0.0, f64::max);
    writeln!(summary, "{preset:?},{},{N},20000,0,{hash:016x},{gdp_tick1:.12},{gdp_terminal:.12},{gdp_first20:.12},{gdp_last20:.12},{regression:.12},{late_share:.12},{late_unemp:.12},{late_debt:.12},{late_shortage:.12},{late_wage:.12},{late_cpi:.12},{late_deflator:.12},{late_direct:.12},{late_tfp:.12},{floor_share:.12},{zero_wage_share:.12},{min_wage:.12},{max_wage:.12}", freeze.name())?;
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let out = PathBuf::from(std::env::args().nth(1).unwrap_or_else(|| "analysis/preset_impl/wage_task2".into()));
    fs::create_dir_all(&out)?;
    let mut summary = BufWriter::new(File::create(out.join("factorial_20k.csv"))?);
    let mut trace = BufWriter::new(File::create(out.join("trace_selected.csv"))?);
    writeln!(summary,"preset,freeze,ticks,sfc_checks,max_abs_sfc_raw,trajectory_hash,gdp_tick1,gdp_terminal,gdp_first20_mean,gdp_last20_mean,gdp_regression_pct,late20_wage_share,late20_unemployment,late20_private_debt_gdp,late20_shortage,late20_nominal_wage,late20_cpi,late20_gdp_deflator,direct_labor_sum_terminal,tfp_mean_terminal,wage_floor_bind_share,exact_zero_nominal_wage_tick_share,min_wage,max_wage")?;
    writeln!(trace,"preset,freeze,tick,real_gdp,nominal_gdp,cpi,gdp_deflator,nominal_wage,wage_share,unemployment,shortage,total_desired_labor,productive_labor_cap,labor_scale,actual_sector_labor,direct_labor_sum,tfp_mean,private_debt_gdp,sfc_raw")?;
    for preset in [PhysicsPreset::Legacy, PhysicsPreset::Marxian] {
        for freeze in [Freeze::None, Freeze::Direct, Freeze::Tfp, Freeze::Both] { run(preset, freeze, &mut summary, &mut trace)?; }
    }
    clear_env();
    Ok(())
}
