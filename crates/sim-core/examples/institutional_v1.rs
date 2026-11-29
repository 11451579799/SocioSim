use sim_core::{AblationConfig, PhysicsPreset, PolicyPrimitives, PresetSuite, SimulationEngine, TickReport};
use sim_core::physics::{MonetaryPolicyRule, NominalAnchor};
use std::error::Error;
use std::fs::{self, File};
use std::io::{BufWriter, Write};

const TICKS: usize = 20_000;
const WINDOW: usize = 4_000;
const FNV_OFFSET: u64 = 0xcbf29ce484222325;
const FNV_PRIME: u64 = 0x100000001b3;

// Same historical hash input as preset_suite_longrun: TickReport before its
// diagnostic suffix, then the exact raw SFC residual and a newline.
fn historical_report_bytes(report: &TickReport) -> Vec<u8> {
    let mut bytes = serde_json::to_vec(report).expect("serializable report");
    let marker = b",\"effective_lending_rate\":";
    let start = bytes.windows(marker.len()).position(|window| window == marker)
        .expect("known diagnostic suffix");
    bytes.truncate(start);
    bytes.push(b'}');
    bytes
}

fn cycle(gdp: &[f64]) -> (usize, f64) {
    // Centered 120-month moving average removes slow growth. Search only
    // 36..=96-month periods; report strongest power divided by median power.
    let trend: Vec<f64> = (0..gdp.len()).map(|i| {
        let lo = i.saturating_sub(60);
        let hi = (i + 61).min(gdp.len());
        gdp[lo..hi].iter().sum::<f64>() / (hi - lo) as f64
    }).collect();
    let residual: Vec<f64> = gdp.iter().zip(trend).map(|(x, t)| x / t.max(1e-9) - 1.0).collect();
    let mut powers: Vec<(usize, f64)> = (36..=96).map(|period| {
        let omega = std::f64::consts::TAU / period as f64;
        let (mut c, mut s) = (0.0, 0.0);
        for (i, x) in residual.iter().enumerate() {
            c += x * (omega * i as f64).cos();
            s += x * (omega * i as f64).sin();
        }
        (period, (c * c + s * s) / residual.len() as f64)
    }).collect();
    let strongest = *powers.iter().max_by(|a, b| a.1.total_cmp(&b.1)).unwrap();
    powers.sort_by(|a, b| a.1.total_cmp(&b.1));
    (strongest.0, strongest.1 / powers[powers.len() / 2].1.max(1e-30))
}

fn run(id: &str, seed: u64, out_dir: &str, summary: &mut impl Write) -> Result<(), Box<dyn Error>> {
    let physics = match id {
        "t1" => {
            let mut p = PresetSuite::all().into_iter().find(|s| s.id == "reality_anchored")
                .expect("frozen suite").physics;
            p.nominal_anchor = NominalAnchor::InflationTarget;
            p.monetary_policy_rule = MonetaryPolicyRule::Taylor1993;
            p.bohn_fiscal_feedback = 0.075;
            p.government_debt_target = 0.60;
            p.unemployment_insurance_replacement_rate = Some(0.50);
            p.wage_floor_fraction = 0.95;
            p.bargaining_coverage = 0.80;
            p
        }
        "legacy" => PhysicsPreset::Legacy.physics(),
        "keynesian_sfc" => PhysicsPreset::KeynesianSfc.physics(),
        _ => unreachable!(),
    };
    // Explicitly keep the four reality_anchored overrides and credit limit.
    if id == "t1" {
        assert_eq!(physics.labor_dispute_labor_loss_scale, 0.10);
        assert_eq!(physics.wage_share_target, 0.55);
        assert_eq!(physics.wage_share_adjustment, 0.20);
        assert_eq!(physics.firm_credit_to_gdp_limit, 1.00);
    }
    physics.validate_physics()?;
    let mut engine = SimulationEngine::new(seed, AblationConfig::default());
    engine.set_world_physics(physics)?;
    let policy = PolicyPrimitives::default();
    let mut hash = FNV_OFFSET;
    let mut sums = [0.0; 4];
    let mut gdps = Vec::with_capacity(WINDOW);
    let mut previous_cpi = None;
    let mut series = BufWriter::new(File::create(format!("{out_dir}/{id}_seed{seed}_last20.csv"))?);
    writeln!(series, "tick,real_gdp,unemployment_rate,wage_share,cpi,cpi_annualized,private_debt_gdp_annual,sfc_raw")?;
    for tick in 1..=TICKS {
        let report = engine.step(policy.clone())?;
        let raw = engine.state.ledger.net_financial_assets_raw()?;
        assert_eq!(raw, 0_i128, "{id} seed={seed} tick={tick}");
        for b in historical_report_bytes(&report).iter().chain(raw.to_string().as_bytes()) {
            hash ^= u64::from(*b);
            hash = hash.wrapping_mul(FNV_PRIME);
        }
        hash ^= u64::from(b'\n');
        hash = hash.wrapping_mul(FNV_PRIME);
        let inflation = previous_cpi.map_or(0.0, |p: f64| 12.0 * (report.cpi / p - 1.0));
        previous_cpi = Some(report.cpi);
        if tick > TICKS - WINDOW {
            let values = [report.unemployment_rate, report.marxian.wage_share,
                inflation, report.private_debt_to_gdp_annual];
            for (sum, value) in sums.iter_mut().zip(values) { *sum += value; }
            gdps.push(report.real_gdp);
            writeln!(series, "{tick},{},{},{},{},{},{},{}", report.real_gdp,
                report.unemployment_rate, report.marxian.wage_share, report.cpi, inflation,
                report.private_debt_to_gdp_annual, raw)?;
        }
    }
    let means = sums.map(|x| x / WINDOW as f64);
    let (period, prominence) = cycle(&gdps);
    let cycle_pass = (36..=96).contains(&period) && prominence >= 2.0;
    writeln!(summary, "{id},{seed},{TICKS},{WINDOW},0,{hash:016x},{},{},{},{},{period},{prominence},{},{},{},{},{}",
        means[0], means[1], means[2], means[3],
        (0.035..=0.075).contains(&means[0]), (0.57..=0.60).contains(&means[1]),
        (0.01..=0.03).contains(&means[2]), (0.60..=0.90).contains(&means[3]), cycle_pass)?;
    println!("{id} seed={seed} exact=20000 hash={hash:016x} unemployment={} wage_share={} cpi_ann={} debt={} cycle={period} prominence={prominence}",
        means[0], means[1], means[2], means[3]);
    Ok(())
}

fn main() -> Result<(), Box<dyn Error>> {
    let out_dir = concat!(env!("CARGO_MANIFEST_DIR"), "/../../analysis/calibration/institutional_v1");
    fs::create_dir_all(out_dir)?;
    let mut summary = BufWriter::new(File::create(format!("{out_dir}/summary.csv"))?);
    writeln!(summary, "config,seed,ticks,last20_ticks,max_abs_sfc_raw,trajectory_fnv1a64,unemployment_mean,wage_share_mean,cpi_annualized_mean,private_debt_gdp_annual_mean,cycle_period_months,cycle_peak_to_median_power,gate_unemployment,gate_wage_share,gate_cpi,gate_private_debt,gate_cycle")?;
    for seed in [42, 1, 2] { run("t1", seed, out_dir, &mut summary)?; }
    for id in ["legacy", "keynesian_sfc"] { run(id, 42, out_dir, &mut summary)?; }
    Ok(())
}
